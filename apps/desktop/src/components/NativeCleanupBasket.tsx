import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { FileNode } from "@slothspace/shared-types";
import { findNode } from "@slothspace/treemap-engine";
import { BasketIcon, CheckIcon, CloseIcon, ExternalIcon, RefreshIcon, ShieldIcon } from "./Icons";
import {
  cancelCleanupExecution,
  confirmCleanupPlan,
  createCleanupDraft,
  dismissCleanupDraftProposal,
  executeCleanupPlan,
  importCleanupDraftProposal,
  listCleanupDraftInbox,
  openCleanupItemLocation,
  previewCleanupPlan,
  reviseCleanupPlan,
  subscribeCleanupProgress,
  type CleanupConfirmationDto,
  type CleanupDraftProposalDto,
  type CleanupExecutionDto,
  type CleanupItemExecutionStatus,
  type CleanupPlanDto,
  type CleanupPlanItemDto,
  type CleanupPreviewDto,
  type ImportCleanupDraftResponseDto,
} from "../lib/cleanupClient";
import { createScanAttemptId, rescanCurrentRoot } from "../lib/scanClient";
import { formatDecimalBytes, formatSignedDecimalBytes } from "../lib/format";
import { currentRoot, useAppStore } from "../store/appStore";
import { useI18n } from "../lib/i18n";

const errorText = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : fallback;

type BasketFilter = "all" | "ready" | "blocked" | "high";
type BasketSort = "risk" | "size" | "path";

const riskRank = (risk: string) =>
  risk === "blocked" ? 3 : risk === "high" ? 2 : risk === "medium" ? 1 : 0;

const itemName = (item: CleanupPlanItemDto) =>
  item.displayPath.split(/\\/).at(-1) || item.displayPath;

const fallbackSelectedNode = (nodeId: string): FileNode => ({
  id: nodeId,
  parentId: "unknown",
  name: `#${nodeId}`,
  path: `#${nodeId}`,
  kind: "file",
  logicalSize: 0,
  allocatedSize: null,
  fileCount: 0,
  directoryCount: 0,
  modifiedAt: null,
  category: "unknown",
  risk: "high",
  scanState: "complete",
});

export function NativeCleanupBasket() {
  const reduced = useReducedMotion();
  const state = useAppStore();
  const t = useI18n(state.locale);
  const c = t.cleanup;
  const [plan, setPlan] = useState<CleanupPlanDto | null>(null);
  const [preview, setPreview] = useState<CleanupPreviewDto | null>(null);
  const [confirmation, setConfirmation] = useState<CleanupConfirmationDto | null>(null);
  const [execution, setExecution] = useState<CleanupExecutionDto | null>(null);
  const [reviewed, setReviewed] = useState(false);
  const [busy, setBusy] = useState<"preview" | "confirm" | "execute" | "retry" | "import" | null>(
    null,
  );
  const [message, setMessage] = useState<string | null>(null);
  const [filter, setFilter] = useState<BasketFilter>("all");
  const [sort, setSort] = useState<BasketSort>("risk");
  const [expandedItemIds, setExpandedItemIds] = useState<Set<string>>(() => new Set());
  const [openingItemId, setOpeningItemId] = useState<string | null>(null);
  const [liveProgress, setLiveProgress] = useState<Record<string, CleanupItemExecutionStatus>>({});
  const [draftInbox, setDraftInbox] = useState<CleanupDraftProposalDto[]>([]);
  const [importedDraft, setImportedDraft] = useState<ImportCleanupDraftResponseDto | null>(null);
  const openerRef = useRef<HTMLElement | null>(null);
  const closeButtonRef = useRef<HTMLButtonElement | null>(null);
  const wasOpenRef = useRef(false);
  const root = currentRoot(state);
  const taskId = state.realScan.taskId;
  const activeNodeMap = state.realScan.projectedRoot
    ? state.realScan.projectedNodeMap
    : state.realScan.livePreviewNodeMap;

  // 在 Rust 紧凑索引模式下，搜索结果或已切走的分页节点可能不在当前 projectedRoot 中；
  // 依次从活跃索引 Map、搜索缓存、加入篮子时留存的展示快照与树中解析，绝不静默丢失已选 nodeId。
  const selectedNodes = useMemo(
    () =>
      state.nativeCleanupNodeIds.map(
        (nodeId) =>
          activeNodeMap?.get(nodeId) ??
          state.realScan.indexedSearchNodes.get(nodeId) ??
          state.nativeCleanupSnapshots[nodeId] ??
          findNode(root, nodeId) ??
          fallbackSelectedNode(nodeId),
      ),
    [
      activeNodeMap,
      root,
      state.nativeCleanupNodeIds,
      state.nativeCleanupSnapshots,
      state.realScan.indexedSearchNodes,
    ],
  );

  const agentNoteByNodeId = useMemo(() => {
    const map = new Map<string, { reason: string; evidenceTags: string[] }>();
    if (!importedDraft) return map;
    for (const note of importedDraft.itemNotes) {
      map.set(note.nodeId, { reason: note.reason, evidenceTags: note.evidenceTags });
    }
    return map;
  }, [importedDraft]);

  useEffect(() => {
    setPlan(null);
    setPreview(null);
    setConfirmation(null);
    setExecution(null);
    setReviewed(false);
    setMessage(null);
    setExpandedItemIds(new Set());
    setLiveProgress({});
    setImportedDraft(null);
  }, [state.nativeCleanupNodeIds]);

  useEffect(() => {
    if (!state.nativeCleanupOpen || confirmation || execution) return;
    let active = true;
    void listCleanupDraftInbox()
      .then((drafts) => {
        if (active) setDraftInbox(drafts);
      })
      .catch(() => {
        if (active) setDraftInbox([]);
      });
    return () => {
      active = false;
    };
  }, [state.nativeCleanupOpen, confirmation, execution]);

  useEffect(() => {
    if (!confirmation || busy !== "execute") return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void subscribeCleanupProgress((event) => {
      if (cancelled || event.planId !== confirmation.plan.planId) return;
      setLiveProgress((current) => ({ ...current, [event.itemId]: event.status }));
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [busy, confirmation]);

  const previewItems = useMemo(() => {
    if (!preview) return [];
    const issueByItem = new Map(preview.issues.map((issue) => [issue.itemId, issue]));
    return preview.plan.items
      .map((item) => ({ item, issue: issueByItem.get(item.id) }))
      .filter(({ item, issue }) => {
        if (filter === "ready") return !issue;
        if (filter === "blocked") return Boolean(issue);
        if (filter === "high") return item.risk === "high" || item.risk === "blocked";
        return true;
      })
      .sort((left, right) => {
        if (sort === "path") return left.item.displayPath.localeCompare(right.item.displayPath);
        if (sort === "size") {
          const leftSize = BigInt(left.item.logicalBytes);
          const rightSize = BigInt(right.item.logicalBytes);
          return leftSize === rightSize ? 0 : leftSize > rightSize ? -1 : 1;
        }
        const byRisk = riskRank(right.item.risk) - riskRank(left.item.risk);
        return byRisk || left.item.displayPath.localeCompare(right.item.displayPath);
      });
  }, [filter, preview, sort]);

  const retryableNodeIds = useMemo(() => {
    if (!execution) return [];
    const retryableStatuses = new Set(["failed", "skipped", "cancelled"]);
    return execution.items.flatMap((result) => {
      if (!retryableStatuses.has(result.status)) return [];
      const item = execution.plan.items.find((candidate) => candidate.id === result.itemId);
      return item ? [item.nodeId] : [];
    });
  }, [execution]);

  const retryIsSafe = Boolean(
    execution &&
    retryableNodeIds.length &&
    execution.unknown === 0 &&
    !execution.persistenceDegraded &&
    !execution.rescanRequired,
  );

  const liveProgressStats = useMemo(() => {
    const total = preview?.executableItemCount ?? confirmation?.plan.items.length ?? 0;
    const finishedStatuses = new Set<CleanupItemExecutionStatus>([
      "succeeded",
      "skipped",
      "failed",
      "cancelled",
      "unknown",
    ]);
    const done = Object.values(liveProgress).filter((status) =>
      finishedStatuses.has(status),
    ).length;
    return { done, total };
  }, [confirmation?.plan.items.length, liveProgress, preview?.executableItemCount]);

  useEffect(() => {
    const wasOpen = wasOpenRef.current;
    if (state.nativeCleanupOpen && !wasOpen) {
      openerRef.current =
        document.activeElement instanceof HTMLElement ? document.activeElement : null;
      window.requestAnimationFrame(() => closeButtonRef.current?.focus());
    } else if (!state.nativeCleanupOpen && wasOpen) {
      const opener = openerRef.current;
      window.requestAnimationFrame(() => {
        if (opener?.isConnected) opener.focus();
      });
    }
    wasOpenRef.current = state.nativeCleanupOpen;
  }, [state.nativeCleanupOpen]);

  const close = () => state.setNativeCleanupOpen(false);

  const startPreview = async () => {
    if (!taskId || !selectedNodes.length) return;
    setBusy("preview");
    setMessage(null);
    setImportedDraft(null);
    try {
      const draft = await createCleanupDraft(
        taskId,
        selectedNodes.map((node) => node.id),
      );
      setPlan(draft);
      setPreview(await previewCleanupPlan(draft));
    } catch (error) {
      setMessage(errorText(error, c.fallbackError));
    } finally {
      setBusy(null);
    }
  };

  const importExternalDraft = async (draftId: string) => {
    setBusy("import");
    setMessage(null);
    try {
      const imported = await importCleanupDraftProposal(draftId);
      const nextPreview = await previewCleanupPlan(imported.plan);
      setImportedDraft(imported);
      setPlan(imported.plan);
      setPreview(nextPreview);
      setConfirmation(null);
      setExecution(null);
      setReviewed(false);
      setExpandedItemIds(new Set());
      setDraftInbox((current) => current.filter((item) => item.draftId !== draftId));
    } catch (error) {
      setMessage(errorText(error, c.fallbackError));
    } finally {
      setBusy(null);
    }
  };

  const dismissExternalDraft = async (draftId: string) => {
    setMessage(null);
    try {
      await dismissCleanupDraftProposal(draftId);
      setDraftInbox((current) => current.filter((item) => item.draftId !== draftId));
    } catch (error) {
      setMessage(errorText(error, c.fallbackError));
    }
  };

  const revise = async (
    change:
      | { type: "set-selected"; itemId: string; selected: boolean }
      | { type: "set-user-data-acknowledged"; itemId: string; acknowledged: boolean },
  ) => {
    if (!preview) return;
    setBusy("preview");
    setMessage(null);
    try {
      const revised = await reviseCleanupPlan(preview.plan, change);
      setPlan(revised);
      setPreview(await previewCleanupPlan(revised));
      setReviewed(false);
    } catch (error) {
      setMessage(errorText(error, c.fallbackError));
    } finally {
      setBusy(null);
    }
  };

  const confirm = async () => {
    if (!preview || !preview.isConfirmable || !reviewed) return;
    setBusy("confirm");
    setMessage(null);
    try {
      setConfirmation(await confirmCleanupPlan(preview));
    } catch (error) {
      setMessage(errorText(error, c.fallbackError));
    } finally {
      setBusy(null);
    }
  };

  const execute = async () => {
    if (!confirmation) return;
    setBusy("execute");
    setMessage(null);
    setLiveProgress({});
    try {
      setExecution(await executeCleanupPlan(confirmation));
    } catch (error) {
      setMessage(errorText(error, c.fallbackError));
    } finally {
      setBusy(null);
    }
  };

  const cancelRemaining = async () => {
    if (!confirmation) return;
    try {
      await cancelCleanupExecution(confirmation.plan.planId);
      setMessage(c.cancelRequestedMessage);
    } catch (error) {
      setMessage(errorText(error, c.fallbackError));
    }
  };

  const openLocation = async (planId: string, itemId: string) => {
    setOpeningItemId(itemId);
    setMessage(null);
    try {
      await openCleanupItemLocation(planId, itemId);
    } catch (error) {
      setMessage(errorText(error, c.fallbackError));
    } finally {
      setOpeningItemId(null);
    }
  };

  const copyDisplayPath = async (path: string) => {
    setMessage(null);
    try {
      if (!navigator.clipboard?.writeText) throw new Error(c.clipboardUnavailable);
      await navigator.clipboard.writeText(path);
      setMessage(c.copiedDisplayPathMessage);
    } catch (error) {
      setMessage(errorText(error, c.fallbackError));
    }
  };

  const retryUnfinished = async () => {
    if (!execution || !retryIsSafe || !retryableNodeIds.length) return;
    setBusy("retry");
    setMessage(null);
    try {
      const draft = await createCleanupDraft(execution.plan.taskId, retryableNodeIds);
      const nextPreview = await previewCleanupPlan(draft);
      setPlan(draft);
      setPreview(nextPreview);
      setConfirmation(null);
      setExecution(null);
      setReviewed(false);
      setExpandedItemIds(new Set());
      setMessage(c.retryCreatedMessage(retryableNodeIds.length));
    } catch (error) {
      setMessage(errorText(error, c.fallbackError));
    } finally {
      setBusy(null);
    }
  };

  const triggerManualRescan = async () => {
    const current = useAppStore.getState();
    const activeTaskId = current.realScan.taskId;
    if (!activeTaskId || current.realScan.status !== "completed") {
      close();
      current.goHome();
      return;
    }
    const attemptId = createScanAttemptId();
    if (!current.beginRealScan("starting", attemptId)) return;
    try {
      const response = await rescanCurrentRoot(activeTaskId, attemptId);
      useAppStore
        .getState()
        .bindRealTask(attemptId, response.taskId, response.rootLabel, response.rootLabelEscaped);
    } catch {
      useAppStore
        .getState()
        .failRealScanStart(
          attemptId,
          state.locale === "zh"
            ? "无法核实原扫描范围，请返回启动页重新选择文件夹。"
            : "The previous scan range could not be verified. Return to Start and choose a folder.",
        );
    }
  };

  const hasDescendantBlocker = Boolean(
    preview?.issues.some(
      (issue) => issue.code === "reparse-descendant" || issue.code === "incomplete-descendant",
    ),
  );

  return (
    <AnimatePresence>
      {state.nativeCleanupOpen && (
        <>
          <motion.button
            className="drawer-backdrop"
            aria-label={c.closeBackdropAria}
            type="button"
            onClick={close}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: reduced ? 0 : 0.16 }}
          />
          <motion.aside
            className="basket-drawer native-basket-drawer"
            data-testid="native-cleanup-basket"
            role="dialog"
            aria-modal="true"
            aria-label={c.drawerAriaLabel}
            initial={{ x: "100%" }}
            animate={{ x: 0 }}
            exit={{ x: "100%" }}
            transition={{ duration: reduced ? 0 : 0.24, ease: [0.16, 1, 0.3, 1] }}
          >
            <header className="basket-header">
              <div>
                <h2>
                  {execution ? c.headingResult : confirmation ? c.headingLocked : c.headingDraft}
                </h2>
                <p className="dialog-context">{c.contextBadge}</p>
              </div>
              <button
                ref={closeButtonRef}
                className="icon-button"
                type="button"
                onClick={close}
                aria-label={t.close}
              >
                <CloseIcon />
              </button>
            </header>

            <div className="basket-summary native-basket-summary">
              <span>{preview ? c.summaryPreviewLabel : c.summarySelectedLabel}</span>
              <strong>
                {preview
                  ? c.summaryExecutableCount(preview.executableItemCount)
                  : c.summarySelectedCount(selectedNodes.length)}
              </strong>
              <p>
                {preview?.estimatedSourceRemovalBytes
                  ? c.summaryEstimatedMove(
                      formatDecimalBytes(preview.estimatedSourceRemovalBytes, state.locale),
                    )
                  : c.summaryRustAuthorityNote}
              </p>
            </div>

            <div className="basket-scroll native-basket-scroll">
              {!plan && !execution && draftInbox.length > 0 && (
                <section className="native-draft-inbox" aria-label={c.draftInboxTitle}>
                  <div className="native-draft-inbox-head">
                    <strong>{c.draftInboxTitle}</strong>
                    <span className="native-draft-badge">{c.draftInboxBadge}</span>
                  </div>
                  <p className="native-draft-hint">{c.draftInboxHint}</p>
                  {draftInbox.map((entry) => (
                    <article className="native-draft-card" key={entry.draftId}>
                      <div className="native-draft-card-head">
                        <h3>{entry.title}</h3>
                        <small>
                          {entry.sourceAgent} · {c.summarySelectedCount(entry.itemCount)}
                        </small>
                      </div>
                      {entry.summary && <p>{entry.summary}</p>}
                      <small className="native-draft-root">{entry.rootDisplayLabel}</small>
                      <div className="native-draft-actions">
                        <button
                          type="button"
                          className="primary-button"
                          disabled={busy !== null}
                          onClick={() => void importExternalDraft(entry.draftId)}
                        >
                          {busy === "import" ? c.draftImportingButton : c.draftImportButton}
                        </button>
                        <button
                          type="button"
                          className="secondary-button"
                          disabled={busy !== null}
                          onClick={() => void dismissExternalDraft(entry.draftId)}
                        >
                          {c.draftDismissButton}
                        </button>
                      </div>
                    </article>
                  ))}
                </section>
              )}

              {!plan &&
                !execution &&
                selectedNodes.map((node, index) => (
                  <article className="basket-item" key={node.id}>
                    <div className="basket-index">{String(index + 1).padStart(2, "0")}</div>
                    <div className="basket-item-copy">
                      <div>
                        <span>{c.pendingPreviewTag}</span>
                        <strong>
                          {node.logicalSizeExact
                            ? formatDecimalBytes(node.logicalSizeExact, state.locale)
                            : c.sizePendingCheck}
                        </strong>
                      </div>
                      <h3>{node.name}</h3>
                      <p>{node.path}</p>
                    </div>
                    <button
                      className="plain-icon basket-remove"
                      type="button"
                      onClick={() => state.removeNativeCleanupNode(node.id)}
                      aria-label={c.removeItemAria(node.name)}
                    >
                      <CloseIcon size={15} />
                    </button>
                  </article>
                ))}

              {preview && !execution && (
                <>
                  {importedDraft && (
                    <div className="native-agent-banner" role="note">
                      <ShieldIcon size={15} />
                      <div>
                        <strong>
                          {c.draftOriginBanner(importedDraft.sourceAgent, importedDraft.title)}
                        </strong>
                        {importedDraft.skippedItems.length > 0 && (
                          <small>{c.draftSkippedSummary(importedDraft.skippedItems.length)}</small>
                        )}
                      </div>
                    </div>
                  )}
                  <div className="native-basket-tools" aria-label={c.toolsAria}>
                    <label>
                      <span>{c.filterLabel}</span>
                      <select
                        aria-label={c.filterAria}
                        value={filter}
                        onChange={(event) => setFilter(event.currentTarget.value as BasketFilter)}
                      >
                        <option value="all">{c.filterAll(preview.plan.items.length)}</option>
                        <option value="ready">{c.filterReady}</option>
                        <option value="blocked">{c.filterBlocked}</option>
                        <option value="high">{c.filterHigh}</option>
                      </select>
                    </label>
                    <label>
                      <span>{c.sortLabel}</span>
                      <select
                        aria-label={c.sortAria}
                        value={sort}
                        onChange={(event) => setSort(event.currentTarget.value as BasketSort)}
                      >
                        <option value="risk">{c.sortRisk}</option>
                        <option value="size">{c.sortSize}</option>
                        <option value="path">{c.sortPath}</option>
                      </select>
                    </label>
                    <span aria-live="polite">
                      {c.showingCount(previewItems.length, preview.plan.items.length)}
                    </span>
                  </div>
                  {hasDescendantBlocker && (
                    <p className="native-partial-guidance">{c.partialGuidanceNote}</p>
                  )}
                  {previewItems.map(({ item, issue }, index) => {
                    const sensitive = item.category === "user-data" || item.category === "unknown";
                    const acknowledgementRelevant =
                      sensitive && (!issue || issue.code === "missing-user-data-acknowledgement");
                    const expanded = expandedItemIds.has(item.id);
                    const agentNote = agentNoteByNodeId.get(item.nodeId);
                    const itemLiveStatus = liveProgress[item.id];
                    return (
                      <article
                        className={`basket-item ${issue ? "basket-item-blocked" : ""}`}
                        key={item.id}
                      >
                        <div className="basket-index">{String(index + 1).padStart(2, "0")}</div>
                        <div className="basket-item-copy">
                          <div>
                            <span>
                              {itemLiveStatus
                                ? (t.executionStatuses[itemLiveStatus] ?? itemLiveStatus)
                                : issue
                                  ? c.itemStatusBlocked
                                  : c.itemStatusRecycle}
                            </span>
                            <strong>{formatDecimalBytes(item.logicalBytes, state.locale)}</strong>
                          </div>
                          <h3>{itemName(item)}</h3>
                          <p className={expanded ? "path-expanded" : undefined}>
                            {item.displayPath}
                          </p>
                          {agentNote && (
                            <small className="native-agent-note">
                              {c.draftReasonPrefix}
                              {agentNote.reason}
                            </small>
                          )}
                          {issue && <small className="native-preview-issue">{issue.message}</small>}
                          {acknowledgementRelevant && (
                            <label className="native-acknowledgement">
                              <input
                                type="checkbox"
                                checked={item.userDataAcknowledged}
                                disabled={busy !== null || confirmation !== null}
                                onChange={(event) =>
                                  void revise({
                                    type: "set-user-data-acknowledged",
                                    itemId: item.id,
                                    acknowledged: event.currentTarget.checked,
                                  })
                                }
                              />
                              <span>{c.userDataAckLabel}</span>
                            </label>
                          )}
                          <div className="native-item-actions">
                            <button
                              type="button"
                              aria-expanded={expanded}
                              onClick={() =>
                                setExpandedItemIds((current) => {
                                  const next = new Set(current);
                                  if (expanded) next.delete(item.id);
                                  else next.add(item.id);
                                  return next;
                                })
                              }
                            >
                              {expanded ? c.collapse : c.expand}
                            </button>
                            <button
                              type="button"
                              onClick={() => void copyDisplayPath(item.displayPath)}
                            >
                              {c.copyPath}
                            </button>
                            <button
                              type="button"
                              disabled={openingItemId === item.id || busy === "execute"}
                              onClick={() => void openLocation(preview.plan.planId, item.id)}
                            >
                              <ExternalIcon size={12} />
                              {openingItemId === item.id ? c.openingLocation : c.openLocation}
                            </button>
                          </div>
                          {expanded && (
                            <dl className="native-item-details">
                              <div>
                                <dt>{c.detailCategory}</dt>
                                <dd>{item.category}</dd>
                              </div>
                              <div>
                                <dt>{c.detailRisk}</dt>
                                <dd>{item.risk}</dd>
                              </div>
                              <div>
                                <dt>{c.detailAllocatedEstimate}</dt>
                                <dd>{formatDecimalBytes(item.allocatedBytes, state.locale)}</dd>
                              </div>
                            </dl>
                          )}
                        </div>
                        <label className="native-select" title={c.selectItemTitle}>
                          <input
                            type="checkbox"
                            checked={item.selected}
                            disabled={busy !== null || confirmation !== null}
                            onChange={(event) =>
                              void revise({
                                type: "set-selected",
                                itemId: item.id,
                                selected: event.currentTarget.checked,
                              })
                            }
                          />
                          <span className="sr-only">{c.selectItemSrOnly}</span>
                        </label>
                      </article>
                    );
                  })}
                  {!previewItems.length && (
                    <div className="basket-empty native-filter-empty">
                      <ShieldIcon size={24} />
                      <h3>{c.filterEmptyTitle}</h3>
                      <p>{c.filterEmptyDesc}</p>
                    </div>
                  )}
                  {!preview.issues.length && (
                    <div className="native-safe-state">
                      <CheckIcon size={16} /> {c.safePreviewReady}
                    </div>
                  )}
                </>
              )}

              {execution && (
                <section className="native-execution-result" aria-live="polite">
                  <div className={`native-result-mark status-${execution.plan.status}`}>
                    {execution.plan.status === "completed" ? (
                      <CheckIcon size={18} />
                    ) : (
                      <ShieldIcon size={18} />
                    )}
                  </div>
                  <h3>
                    {execution.plan.status === "completed"
                      ? c.resultCompletedTitle
                      : execution.plan.status === "cancelled"
                        ? c.resultCancelledTitle
                        : execution.plan.status === "failed"
                          ? c.resultFailedTitle
                          : execution.plan.status === "unknown"
                            ? c.resultUnknownTitle
                            : c.resultPartialTitle}
                  </h3>
                  <p>
                    {c.resultCountsSummary(
                      execution.succeeded,
                      execution.skipped,
                      execution.failed,
                      execution.cancelled,
                      execution.unknown,
                    )}
                  </p>
                  {preview?.estimatedSourceRemovalBytes && (
                    <p>
                      {c.resultEstimateNote(
                        formatDecimalBytes(preview.estimatedSourceRemovalBytes, state.locale),
                      )}
                    </p>
                  )}
                  {execution.rescan && (
                    <div className="native-measurement-grid">
                      <div>
                        <span>{c.rescanStatusLabel}</span>
                        <strong>
                          {execution.rescan.status === "completed"
                            ? c.rescanComplete
                            : c.rescanIncomplete}
                        </strong>
                      </div>
                      <div>
                        <span>{c.rescanLogicalDeltaLabel}</span>
                        <strong>
                          {formatSignedDecimalBytes(execution.rescan.logicalChangeBytes)}
                        </strong>
                        <small>
                          {formatDecimalBytes(execution.rescan.previousLogicalBytes, state.locale)}{" "}
                          → {formatDecimalBytes(execution.rescan.logicalBytes, state.locale)}
                        </small>
                      </div>
                      <div>
                        <span>{c.rescanAllocatedDeltaLabel}</span>
                        <strong>
                          {formatSignedDecimalBytes(execution.rescan.allocatedChangeBytes)}
                        </strong>
                        <small>
                          {formatDecimalBytes(
                            execution.rescan.previousAllocatedBytes,
                            state.locale,
                          )}{" "}
                          → {formatDecimalBytes(execution.rescan.allocatedBytes, state.locale)}
                        </small>
                      </div>
                      <div>
                        <span>{c.rescanVolumeDeltaLabel}</span>
                        <strong>
                          {formatSignedDecimalBytes(execution.rescan.volumeAvailableChangeBytes)}
                        </strong>
                        <small>{c.rescanVolumeDeltaHint}</small>
                      </div>
                    </div>
                  )}
                  {execution.persistenceDegraded && (
                    <p className="native-preview-issue">{c.auditDegradedWarning}</p>
                  )}
                  <div className="native-rescan-note">
                    <ShieldIcon size={16} />
                    <span>{execution.rescan ? c.rescanNoteMeasured : c.rescanNoteUnverified}</span>
                  </div>
                  <div className="native-result-list" aria-label={c.resultListAria}>
                    {execution.items.map((result, index) => {
                      const item = execution.plan.items.find(
                        (candidate) => candidate.id === result.itemId,
                      );
                      if (!item) return null;
                      return (
                        <article
                          className={`native-result-item status-${result.status}`}
                          key={result.itemId}
                        >
                          <span>{String(index + 1).padStart(2, "0")}</span>
                          <div>
                            <strong>{itemName(item)}</strong>
                            <small>{t.executionStatuses[result.status] ?? result.status}</small>
                          </div>
                          <button
                            type="button"
                            onClick={() => void copyDisplayPath(item.displayPath)}
                          >
                            {c.copyPath}
                          </button>
                          {result.status !== "succeeded" && (
                            <button
                              type="button"
                              disabled={openingItemId === item.id}
                              onClick={() => void openLocation(execution.plan.planId, item.id)}
                            >
                              {c.openLocation}
                            </button>
                          )}
                        </article>
                      );
                    })}
                  </div>
                </section>
              )}

              {!selectedNodes.length && !plan && !draftInbox.length && (
                <div className="basket-empty">
                  <BasketIcon size={26} />
                  <h3>{c.emptyTitle}</h3>
                  <p>{c.emptyDesc}</p>
                </div>
              )}
              {message && <p className="native-preview-issue native-service-message">{message}</p>}
            </div>

            <footer className="basket-footer native-basket-footer">
              <div className="safe-note">
                <ShieldIcon size={15} />
                <span>{c.footerSafeNote}</span>
              </div>
              {!preview && !execution && (
                <div>
                  <button
                    className="secondary-button"
                    type="button"
                    onClick={state.clearNativeCleanupNodes}
                    disabled={!selectedNodes.length || busy !== null}
                  >
                    {c.clearButton}
                  </button>
                  <button
                    className="primary-button"
                    type="button"
                    disabled={!taskId || !selectedNodes.length || busy !== null}
                    onClick={() => void startPreview()}
                  >
                    {busy === "preview" ? c.checkingPreview : c.checkPreviewButton}
                  </button>
                </div>
              )}
              {preview && !confirmation && !execution && (
                <div className="native-confirm-controls">
                  <label>
                    <input
                      type="checkbox"
                      checked={reviewed}
                      disabled={!preview.isConfirmable || busy !== null}
                      onChange={(event) => setReviewed(event.currentTarget.checked)}
                    />
                    <span>{c.confirmCheckboxLabel}</span>
                  </label>
                  <button
                    className="primary-button"
                    type="button"
                    disabled={!preview.isConfirmable || !reviewed || busy !== null}
                    onClick={() => void confirm()}
                  >
                    {busy === "confirm" ? c.confirmingButton : c.lockPlanButton}
                  </button>
                </div>
              )}
              {confirmation && !execution && (
                <div className="native-final-controls">
                  <span>{c.lockedNote}</span>
                  {busy === "execute" && liveProgressStats.total > 0 && (
                    <div className="native-progress-strip" role="status" aria-live="polite">
                      <span
                        className="native-progress-fill"
                        style={{
                          width: `${Math.min(
                            100,
                            Math.round((liveProgressStats.done / liveProgressStats.total) * 100),
                          )}%`,
                        }}
                      />
                    </div>
                  )}
                  {busy === "execute" && (
                    <button
                      className="secondary-button"
                      type="button"
                      onClick={() => void cancelRemaining()}
                    >
                      {c.stopRemainingButton}
                    </button>
                  )}
                  <button
                    className="primary-button native-recycle-button"
                    type="button"
                    disabled={busy !== null}
                    onClick={() => void execute()}
                  >
                    {busy === "execute"
                      ? liveProgressStats.total > 0 && liveProgressStats.done > 0
                        ? c.movingProgress(liveProgressStats.done, liveProgressStats.total)
                        : c.movingToRecycle
                      : c.moveToRecycleButton}
                  </button>
                </div>
              )}
              {execution && (
                <div className="native-result-actions">
                  {retryableNodeIds.length > 0 && !retryIsSafe && (
                    <small className="native-retry-note">{c.retryBlockedNote}</small>
                  )}
                  {retryableNodeIds.length > 0 && (
                    <button
                      className="secondary-button"
                      type="button"
                      disabled={!retryIsSafe || busy !== null}
                      title={retryIsSafe ? c.retrySafeTitle : c.retryUnsafeTitle}
                      onClick={() => void retryUnfinished()}
                    >
                      {busy === "retry"
                        ? c.rebuildingDraft
                        : c.retryUnfinishedButton(retryableNodeIds.length)}
                    </button>
                  )}
                  {execution.succeeded > 0 && (
                    <button
                      className="secondary-button"
                      type="button"
                      onClick={() => void triggerManualRescan()}
                    >
                      <RefreshIcon size={14} />
                      {c.rescanNowButton}
                    </button>
                  )}
                  <button className="primary-button" type="button" onClick={close}>
                    {c.returnToSpaceMap}
                  </button>
                </div>
              )}
            </footer>
          </motion.aside>
        </>
      )}
    </AnimatePresence>
  );
}
