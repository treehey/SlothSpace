import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { useEffect, useMemo, useRef, useState } from "react";
import { findNode } from "@slothspace/treemap-engine";
import { BasketIcon, CheckIcon, CloseIcon, ExternalIcon, ShieldIcon } from "./Icons";
import {
  cancelCleanupExecution,
  confirmCleanupPlan,
  createCleanupDraft,
  executeCleanupPlan,
  openCleanupItemLocation,
  previewCleanupPlan,
  reviseCleanupPlan,
  type CleanupConfirmationDto,
  type CleanupExecutionDto,
  type CleanupPlanItemDto,
  type CleanupPlanDto,
  type CleanupPreviewDto,
} from "../lib/cleanupClient";
import { formatDecimalBytes, formatSignedDecimalBytes } from "../lib/format";
import { currentRoot, useAppStore } from "../store/appStore";
import { useI18n } from "../lib/i18n";

const errorText = (error: unknown, fallback = "清理服务暂时不可用；未执行任何文件操作。") =>
  error instanceof Error ? error.message : fallback;

type BasketFilter = "all" | "ready" | "blocked" | "high";
type BasketSort = "risk" | "size" | "path";

const riskRank = (risk: string) =>
  risk === "blocked" ? 3 : risk === "high" ? 2 : risk === "medium" ? 1 : 0;

const itemName = (item: CleanupPlanItemDto) =>
  item.displayPath.split(/\\/).at(-1) || item.displayPath;

export function NativeCleanupBasket() {
  const reduced = useReducedMotion();
  const state = useAppStore();
  const t = useI18n(state.locale);
  const [plan, setPlan] = useState<CleanupPlanDto | null>(null);
  const [preview, setPreview] = useState<CleanupPreviewDto | null>(null);
  const [confirmation, setConfirmation] = useState<CleanupConfirmationDto | null>(null);
  const [execution, setExecution] = useState<CleanupExecutionDto | null>(null);
  const [reviewed, setReviewed] = useState(false);
  const [busy, setBusy] = useState<"preview" | "confirm" | "execute" | "retry" | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [filter, setFilter] = useState<BasketFilter>("all");
  const [sort, setSort] = useState<BasketSort>("risk");
  const [expandedItemIds, setExpandedItemIds] = useState<Set<string>>(() => new Set());
  const [openingItemId, setOpeningItemId] = useState<string | null>(null);
  const openerRef = useRef<HTMLElement | null>(null);
  const closeButtonRef = useRef<HTMLButtonElement | null>(null);
  const wasOpenRef = useRef(false);
  const root = currentRoot(state);
  const taskId = state.realScan.taskId;
  const selectedNodes = useMemo(
    () =>
      state.nativeCleanupNodeIds.flatMap((nodeId) => {
        const node = findNode(root, nodeId);
        return node ? [node] : [];
      }),
    [root, state.nativeCleanupNodeIds],
  );

  useEffect(() => {
    setPlan(null);
    setPreview(null);
    setConfirmation(null);
    setExecution(null);
    setReviewed(false);
    setMessage(null);
    setExpandedItemIds(new Set());
  }, [state.nativeCleanupNodeIds]);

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
    try {
      const draft = await createCleanupDraft(
        taskId,
        selectedNodes.map((node) => node.id),
      );
      setPlan(draft);
      setPreview(await previewCleanupPlan(draft));
    } catch (error) {
      setMessage(errorText(error));
    } finally {
      setBusy(null);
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
      setMessage(errorText(error));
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
      setMessage(errorText(error));
    } finally {
      setBusy(null);
    }
  };

  const execute = async () => {
    if (!confirmation) return;
    setBusy("execute");
    setMessage(null);
    try {
      setExecution(await executeCleanupPlan(confirmation));
    } catch (error) {
      setMessage(errorText(error));
    } finally {
      setBusy(null);
    }
  };

  const cancelRemaining = async () => {
    if (!confirmation) return;
    try {
      await cancelCleanupExecution(confirmation.plan.planId);
      setMessage("已请求停止尚未开始的项目；正在执行的 Shell 操作会先返回结果。");
    } catch (error) {
      setMessage(errorText(error));
    }
  };

  const openLocation = async (planId: string, itemId: string) => {
    setOpeningItemId(itemId);
    setMessage(null);
    try {
      await openCleanupItemLocation(planId, itemId);
    } catch (error) {
      setMessage(errorText(error));
    } finally {
      setOpeningItemId(null);
    }
  };

  const copyDisplayPath = async (path: string) => {
    setMessage(null);
    try {
      if (!navigator.clipboard?.writeText) throw new Error("系统剪贴板暂时不可用。");
      await navigator.clipboard.writeText(path);
      setMessage("已复制展示路径；复制不会授权任何文件操作。");
    } catch (error) {
      setMessage(errorText(error));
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
      setMessage(
        `已为 ${retryableNodeIds.length} 个未完成项目建立新计划；成功和待核对项目没有加入。`,
      );
    } catch (error) {
      setMessage(errorText(error));
    } finally {
      setBusy(null);
    }
  };

  return (
    <AnimatePresence>
      {state.nativeCleanupOpen && (
        <>
          <motion.button
            className="drawer-backdrop"
            aria-label="关闭清理篮子"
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
            aria-label="Cleanup Basket 安全预演"
            initial={{ x: "100%" }}
            animate={{ x: 0 }}
            exit={{ x: "100%" }}
            transition={{ duration: reduced ? 0 : 0.24, ease: [0.16, 1, 0.3, 1] }}
          >
            <header className="basket-header">
              <div>
                <h2>
                  {execution ? "回收结果" : confirmation ? "准备移入回收站" : "先预演，再决定"}
                </h2>
                <p className="dialog-context">Cleanup Basket · Local only</p>
              </div>
              <button
                ref={closeButtonRef}
                className="icon-button"
                type="button"
                onClick={close}
                aria-label="关闭"
              >
                <CloseIcon />
              </button>
            </header>

            <div className="basket-summary native-basket-summary">
              <span>{preview ? "本次预演" : "已选择"}</span>
              <strong>
                {preview ? `${preview.executableItemCount} 项可执行` : `${selectedNodes.length} 项`}
              </strong>
              <p>
                {preview?.estimatedSourceRemovalBytes
                  ? `预计从当前卷移出 ${formatDecimalBytes(preview.estimatedSourceRemovalBytes)}。`
                  : "大小与可执行性只由本地 Rust 安全服务在预演时决定。"}
              </p>
            </div>

            <div className="basket-scroll native-basket-scroll">
              {!plan &&
                !execution &&
                selectedNodes.map((node, index) => (
                  <article className="basket-item" key={node.id}>
                    <div className="basket-index">{String(index + 1).padStart(2, "0")}</div>
                    <div className="basket-item-copy">
                      <div>
                        <span>待服务端预演</span>
                        <strong>
                          {node.logicalSizeExact
                            ? formatDecimalBytes(node.logicalSizeExact)
                            : "大小待核对"}
                        </strong>
                      </div>
                      <h3>{node.name}</h3>
                      <p>{node.path}</p>
                    </div>
                    <button
                      className="plain-icon basket-remove"
                      type="button"
                      onClick={() => state.removeNativeCleanupNode(node.id)}
                      aria-label={`移除 ${node.name}`}
                    >
                      <CloseIcon size={15} />
                    </button>
                  </article>
                ))}

              {preview && !execution && (
                <>
                  <div className="native-basket-tools" aria-label="篮子查看选项">
                    <label>
                      <span>筛选</span>
                      <select
                        aria-label="按风险和状态筛选"
                        value={filter}
                        onChange={(event) => setFilter(event.currentTarget.value as BasketFilter)}
                      >
                        <option value="all">全部 · {preview.plan.items.length}</option>
                        <option value="ready">可执行</option>
                        <option value="blocked">已阻断</option>
                        <option value="high">高风险</option>
                      </select>
                    </label>
                    <label>
                      <span>排序</span>
                      <select
                        aria-label="篮子排序"
                        value={sort}
                        onChange={(event) => setSort(event.currentTarget.value as BasketSort)}
                      >
                        <option value="risk">风险优先</option>
                        <option value="size">大小优先</option>
                        <option value="path">路径</option>
                      </select>
                    </label>
                    <span aria-live="polite">
                      显示 {previewItems.length} / {preview.plan.items.length}
                    </span>
                  </div>
                  {previewItems.map(({ item, issue }, index) => {
                    const sensitive = item.category === "user-data" || item.category === "unknown";
                    const acknowledgementRelevant =
                      sensitive && (!issue || issue.code === "missing-user-data-acknowledgement");
                    const expanded = expandedItemIds.has(item.id);
                    return (
                      <article
                        className={`basket-item ${issue ? "basket-item-blocked" : ""}`}
                        key={item.id}
                      >
                        <div className="basket-index">{String(index + 1).padStart(2, "0")}</div>
                        <div className="basket-item-copy">
                          <div>
                            <span>{issue ? "已阻断" : "将移入 Windows 回收站"}</span>
                            <strong>{formatDecimalBytes(item.logicalBytes)}</strong>
                          </div>
                          <h3>{itemName(item)}</h3>
                          <p className={expanded ? "path-expanded" : undefined}>
                            {item.displayPath}
                          </p>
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
                              <span>我理解这可能包含用户数据，默认应保留。</span>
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
                              {expanded ? "收起" : "展开"}
                            </button>
                            <button
                              type="button"
                              onClick={() => void copyDisplayPath(item.displayPath)}
                            >
                              复制路径
                            </button>
                            <button
                              type="button"
                              disabled={openingItemId === item.id || busy === "execute"}
                              onClick={() => void openLocation(preview.plan.planId, item.id)}
                            >
                              <ExternalIcon size={12} />
                              {openingItemId === item.id ? "正在打开" : "打开位置"}
                            </button>
                          </div>
                          {expanded && (
                            <dl className="native-item-details">
                              <div>
                                <dt>分类</dt>
                                <dd>{item.category}</dd>
                              </div>
                              <div>
                                <dt>风险</dt>
                                <dd>{item.risk}</dd>
                              </div>
                              <div>
                                <dt>实际占用估算</dt>
                                <dd>{formatDecimalBytes(item.allocatedBytes)}</dd>
                              </div>
                            </dl>
                          )}
                        </div>
                        <label className="native-select" title="仅调整本次预演，不直接操作文件">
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
                          <span className="sr-only">选择此项目</span>
                        </label>
                      </article>
                    );
                  })}
                  {!previewItems.length && (
                    <div className="basket-empty native-filter-empty">
                      <ShieldIcon size={24} />
                      <h3>当前筛选没有项目</h3>
                      <p>调整筛选不会改变计划，也不会绕过阻断项。</p>
                    </div>
                  )}
                  {!preview.issues.length && (
                    <div className="native-safe-state">
                      <CheckIcon size={16} /> 已完成路径、身份与 Space Guard 预演。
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
                      ? "已完成回收站操作"
                      : execution.plan.status === "cancelled"
                        ? "已停止剩余操作"
                        : execution.plan.status === "failed"
                          ? "回收站操作未完成"
                          : execution.plan.status === "unknown"
                            ? "操作结果需要重新核对"
                            : "操作已结束，需要核对"}
                  </h3>
                  <p>
                    成功 {execution.succeeded} 项，跳过 {execution.skipped} 项，失败{" "}
                    {execution.failed} 项，取消 {execution.cancelled} 项，待核对 {execution.unknown}{" "}
                    项。
                  </p>
                  {preview?.estimatedSourceRemovalBytes && (
                    <p>
                      预演估计从源范围移出 {formatDecimalBytes(preview.estimatedSourceRemovalBytes)}
                      ；回收站通常仍占用同一卷空间。
                    </p>
                  )}
                  {execution.rescan && (
                    <div className="native-measurement-grid">
                      <div>
                        <span>复扫状态</span>
                        <strong>
                          {execution.rescan.status === "completed" ? "完整" : "不完整"}
                        </strong>
                      </div>
                      <div>
                        <span>源范围逻辑变化</span>
                        <strong>
                          {formatSignedDecimalBytes(execution.rescan.logicalChangeBytes)}
                        </strong>
                        <small>
                          {formatDecimalBytes(execution.rescan.previousLogicalBytes)} →{" "}
                          {formatDecimalBytes(execution.rescan.logicalBytes)}
                        </small>
                      </div>
                      <div>
                        <span>源范围实际占用变化</span>
                        <strong>
                          {formatSignedDecimalBytes(execution.rescan.allocatedChangeBytes)}
                        </strong>
                        <small>
                          {formatDecimalBytes(execution.rescan.previousAllocatedBytes)} →{" "}
                          {formatDecimalBytes(execution.rescan.allocatedBytes)}
                        </small>
                      </div>
                      <div>
                        <span>卷可用空间变化</span>
                        <strong>
                          {formatSignedDecimalBytes(execution.rescan.volumeAvailableChangeBytes)}
                        </strong>
                        <small>正数表示卷可用空间增加；回收站移动通常接近 0。</small>
                      </div>
                    </div>
                  )}
                  {execution.persistenceDegraded && (
                    <p className="native-preview-issue">审计日志未完整写入；请重新扫描再继续。</p>
                  )}
                  <div className="native-rescan-note">
                    <ShieldIcon size={16} />
                    <span>
                      {execution.rescan
                        ? state.locale === "zh"
                          ? "以上复扫反映当前扫描范围；其他系统活动仍可能影响卷的可用空间。"
                          : "Rescan reflects current scope; external activity may still affect free space."
                        : state.locale === "zh"
                          ? "结果仅表示 Shell 的本次反馈。请重新扫描以确认实际释放空间。"
                          : "Result represents Shell response. Please rescan to verify actual freed space."}
                    </span>
                  </div>
                  <div className="native-result-list" aria-label="逐项回收结果">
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
                            {state.locale === "zh" ? "复制路径" : "Copy Path"}
                          </button>
                          {result.status !== "succeeded" && (
                            <button
                              type="button"
                              disabled={openingItemId === item.id}
                              onClick={() => void openLocation(execution.plan.planId, item.id)}
                            >
                              {state.locale === "zh" ? "打开位置" : "Open Location"}
                            </button>
                          )}
                        </article>
                      );
                    })}
                  </div>
                </section>
              )}

              {!selectedNodes.length && !plan && (
                <div className="basket-empty">
                  <BasketIcon size={26} />
                  <h3>还没有选择项目</h3>
                  <p>从真实 Space Map 中选择内容；服务端会逐项决定能否预演。</p>
                </div>
              )}
              {message && <p className="native-preview-issue native-service-message">{message}</p>}
            </div>

            <footer className="basket-footer native-basket-footer">
              <div className="safe-note">
                <ShieldIcon size={15} />
                <span>只会使用 Windows 回收站；不会永久删除，也不会卸载应用。</span>
              </div>
              {!preview && !execution && (
                <div>
                  <button
                    className="secondary-button"
                    type="button"
                    onClick={state.clearNativeCleanupNodes}
                    disabled={!selectedNodes.length || busy !== null}
                  >
                    清空
                  </button>
                  <button
                    className="primary-button"
                    type="button"
                    disabled={!taskId || !selectedNodes.length || busy !== null}
                    onClick={() => void startPreview()}
                  >
                    {busy === "preview" ? "正在预演…" : "检查预演"}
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
                    <span>我已核对每项影响，并理解它们将移入 Windows 回收站。</span>
                  </label>
                  <button
                    className="primary-button"
                    type="button"
                    disabled={!preview.isConfirmable || !reviewed || busy !== null}
                    onClick={() => void confirm()}
                  >
                    {busy === "confirm" ? "正在确认…" : "锁定此计划"}
                  </button>
                </div>
              )}
              {confirmation && !execution && (
                <div className="native-final-controls">
                  <span>计划已锁定；执行前仍会重新核对对象。</span>
                  {busy === "execute" && (
                    <button
                      className="secondary-button"
                      type="button"
                      onClick={() => void cancelRemaining()}
                    >
                      停止剩余项目
                    </button>
                  )}
                  <button
                    className="primary-button native-recycle-button"
                    type="button"
                    disabled={busy !== null}
                    onClick={() => void execute()}
                  >
                    {busy === "execute" ? "正在移入回收站…" : "移入 Windows 回收站"}
                  </button>
                </div>
              )}
              {execution && (
                <div className="native-result-actions">
                  {retryableNodeIds.length > 0 && !retryIsSafe && (
                    <small className="native-retry-note">
                      当前结果或审计仍需核对。重新扫描后再建立新计划，避免重复处理未知项目。
                    </small>
                  )}
                  {retryableNodeIds.length > 0 && (
                    <button
                      className="secondary-button"
                      type="button"
                      disabled={!retryIsSafe || busy !== null}
                      title={
                        retryIsSafe
                          ? "只把失败、跳过和未开始项目加入全新的预演"
                          : "存在待核对、审计或复扫问题；请先重新扫描"
                      }
                      onClick={() => void retryUnfinished()}
                    >
                      {busy === "retry"
                        ? "正在建立新计划…"
                        : `为 ${retryableNodeIds.length} 项重新预演`}
                    </button>
                  )}
                  <button className="primary-button" type="button" onClick={close}>
                    返回 Space Map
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
