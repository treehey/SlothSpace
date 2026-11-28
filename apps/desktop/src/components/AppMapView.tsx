/**
 * AppMapView.tsx — M4B WP8
 *
 * 展示 Windows 已安装/可识别应用的路径归属 catalog，
 * 当前完成态扫描绑定的安装位置关联与 App Paths 佐证（只读，默认脱敏）。
 *
 * 安全不变量：
 * - 无 uninstall/basket/delete/close-process 操作入口
 * - Unknown ≠ safe：以 "待确认" 标签展示，不显示清理建议
 * - source failure 时显示 Partial/Unavailable 标注，不伪装成 Ready
 * - 不调用任何 write invoke
 */

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { motion, useReducedMotion } from "motion/react";
import { ShieldIcon } from "./Icons";
import { formatDecimalBytes } from "../lib/format";
import { StorageExplanationView } from "./StorageExplanationView";
import { AppSignaturePanel } from "./AppSignaturePanel";
import type { SignatureScope } from "../lib/signatureClient";
import {
  getAppMapSummary,
  getAppMapSubjectDetails,
  cancelAppMapAnalysis,
  AppMapProtocolError,
  type AppMapSubjectDto,
  type AppMapPathAssignmentDto,
  type AppMapSummary,
  type AppMapSubjectDetails,
  type AttributionState,
  type ContentClass,
  type CatalogGenerationDto,
} from "../lib/applicationCatalogClient";

// ── 辅助：错误消息提取 ─────────────────────────────────────────────────────────

const errorMessage = (err: unknown): string => {
  if (err instanceof AppMapProtocolError) return err.message;
  if (err instanceof Error) return err.message;
  return "此扫描的应用说明暂不可用。可以重新扫描后再试，空间地图仍可查看。";
};

// ── 辅助：归属状态展示文本 ─────────────────────────────────────────────────────

const attributionLabel = (state: AttributionState): string => {
  switch (state) {
    case "attributed":
      return "安装位置关联";
    case "shared":
      return "共享";
    case "conflicting":
      return "冲突";
    case "unknown":
      return "待确认";
  }
};

const attributionClass = (state: AttributionState): string => {
  switch (state) {
    case "attributed":
      return "attr-attributed";
    case "shared":
      return "attr-shared";
    case "conflicting":
      return "attr-conflict";
    case "unknown":
      return "attr-unknown";
  }
};

// ── 辅助：内容类型展示文本 ─────────────────────────────────────────────────────

const contentClassLabel = (cls: ContentClass): string => {
  const labels: Record<ContentClass, string> = {
    program: "程序文件",
    cache: "可重建缓存",
    configuration: "配置",
    userData: "用户数据",
    projectData: "项目数据",
    dependency: "依赖包",
    generatedOutput: "构建输出",
    temporary: "临时文件",
    sharedComponent: "共享组件",
    runtime: "运行时",
    installerPackageCache: "安装包缓存",
    suspectedResidual: "疑似残留",
    systemComponent: "系统组件",
    ordinaryFile: "普通文件",
    unknown: "未知类型",
  };
  return labels[cls] ?? "未知类型";
};

// ── 辅助：Catalog 状态标注 ────────────────────────────────────────────────────

const catalogStatusBadge = (
  status: AppMapSummary["catalogStatus"],
  unavailable: string[],
): string | null => {
  if (status === "unavailable") return "Windows 应用来源暂不可用，空间地图仍可查看。";
  if (status === "partial" && unavailable.length > 0)
    return "当前展示已核验的安装位置关联和范围内未找到的位置；来源读取情况见下方，不能代表完整应用占用。";
  return null;
};

// ── 主体行 ─────────────────────────────────────────────────────────────────────

interface SubjectRowProps {
  subject: AppMapSubjectDto;
  selected: boolean;
  onClick: () => void;
}

function SubjectRow({ subject, selected, onClick }: SubjectRowProps) {
  const stale = subject.hasStaleInstallation;
  const incomplete = subject.isIncomplete;

  return (
    <button
      className={`app-list-row${selected ? " selected" : ""}${stale ? " stale" : ""}`}
      type="button"
      onClick={onClick}
      aria-pressed={selected}
      aria-label={`${subject.displayName}${stale ? "（安装位置未找到）" : ""}${incomplete ? "（信息不完整）" : ""}`}
    >
      <span className="app-list-row-body">
        <strong title={subject.displayName}>{subject.displayName}</strong>
        <small>
          {subject.sources.join(" · ")}{" "}
          {stale && <span className="status-tag stale-tag">位置未找到</span>}{" "}
          {incomplete && <span className="status-tag incomplete-tag">不完整</span>}
        </small>
      </span>
      <em>{formatDecimalBytes(subject.logicalBytes)}</em>
    </button>
  );
}

// ── 路径归属列表项 ─────────────────────────────────────────────────────────────

interface AssignmentRowProps {
  assignment: AppMapPathAssignmentDto;
}

function AssignmentRow({ assignment }: AssignmentRowProps) {
  return (
    <article
      className={`assignment-item ${attributionClass(assignment.attributionState)}`}
      aria-label={`${assignment.redactedLocation} - ${attributionLabel(assignment.attributionState)}`}
    >
      <div className="assignment-main">
        <code className="assignment-location">{assignment.redactedLocation}</code>
        <span className={`attr-badge ${attributionClass(assignment.attributionState)}`}>
          {attributionLabel(assignment.attributionState)}
        </span>
      </div>
      <div className="assignment-meta">
        <span>{formatDecimalBytes(assignment.logicalBytes)} 逻辑大小</span>
        <span>{formatDecimalBytes(assignment.allocatedBytes)} 实际占用</span>
        <span>证据：{assignment.evidenceStrength === "moderate" ? "中等" : "有限"}</span>
        <span className="content-class-tag">{contentClassLabel(assignment.contentClass)}</span>
        {assignment.isShared && <span className="status-tag shared-tag">共享</span>}
        {assignment.hasConflict && <span className="status-tag conflict-tag">冲突</span>}
        {assignment.isIncomplete && <span className="status-tag incomplete-tag">不完整</span>}
        {assignment.attributionState === "unknown" && (
          <span className="status-tag unknown-safety-note" title="待确认项不等于安全可删除">
            待确认
          </span>
        )}
      </div>
      {assignment.evidenceCodes.includes("msixInstalledPath") ? (
        <p>
          Windows
          当前用户的包记录提供了此安装目录，且文件身份与本次扫描一致。尚未单独关联可变安装目录或用户数据；关联大小不是可释放空间。
        </p>
      ) : (
        <p>
          注册表记录了此安装位置，且文件身份与当前扫描一致。内容类型仍待确认；关联大小不是可释放空间。
        </p>
      )}
      {assignment.evidenceCodes.includes("appPathsScannedExecutableVerified") && (
        <p>App Paths 还指向此目录内已扫描且身份一致的可执行文件；这不代表独占归属或可安全删除。</p>
      )}
      {assignment.evidenceCodes.includes("shortcutCachedTargetScannedIdentityVerified") && (
        <p>
          开始菜单快捷方式保存的目标与此目录内已扫描文件的身份一致。未启动或修复快捷方式；这不代表独占归属。
        </p>
      )}
      {assignment.evidenceCodes.includes("processSnapshotPathScannedIdentityVerified") && (
        <p>
          本次分析时的进程快照报告了此目录内的可执行路径，路径所指文件与扫描身份一致。这不是实时运行状态，也不代表可安全删除。
        </p>
      )}
      {assignment.hasConflict && <p>多个安装来源指向同一目录或重叠范围，尚不能确定独占归属。</p>}
    </article>
  );
}

// ── 主体详情面板 ───────────────────────────────────────────────────────────────

interface SubjectDetailPanelProps {
  signatureScope: SignatureScope | null;
  subject: AppMapSubjectDto;
  details: AppMapSubjectDetails | null;
  detailsLoading: boolean;
  detailsError: string | null;
  generation: CatalogGenerationDto;
  onLoadMore: () => void;
}

function SubjectDetailPanel({
  signatureScope,
  subject,
  details,
  detailsLoading,
  detailsError,
  onLoadMore,
}: SubjectDetailPanelProps) {
  const reduced = useReducedMotion();
  const assignments = details?.assignments ?? [];
  const hasMore = details?.hasMore ?? false;

  return (
    <motion.div
      className="analysis-content"
      key={subject.subjectId}
      initial={{ opacity: 0, y: reduced ? 0 : 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: reduced ? 0 : 0.16 }}
    >
      {/* 主体概览卡片 */}
      <div className="artifact-map" aria-label={`${subject.displayName} 归属概览`}>
        <article className="artifact-block artifact-ordinary">
          <div>
            <h3>关联逻辑大小</h3>
            <strong>{formatDecimalBytes(subject.logicalBytes)}</strong>
            <small>仅统计本次扫描中的安装目录，关联大小不是可释放空间</small>
          </div>
        </article>
        <article className="artifact-block artifact-unknown">
          <div>
            <h3>证据来源</h3>
            <strong>{subject.sources.join("、") || "无"}</strong>
            <small>
              {subject.installLocationCount} 处安装位置
              {subject.hasStaleInstallation && "（位置未找到）"}
            </small>
          </div>
        </article>
        <article className="artifact-block artifact-user-data">
          <div>
            <h3>解释范围</h3>
            <strong>{subject.hasStaleInstallation ? "安装记录" : "安装位置关联"}</strong>
            <small>
              {subject.hasStaleInstallation ? "未建立路径归属" : "尚未推断缓存、配置或用户数据"}
            </small>
          </div>
        </article>
      </div>

      <div className="analysis-note">
        <ShieldIcon size={16} />
        <div>
          <p>
            {subject.hasStaleInstallation
              ? "注册表中的安装位置在本次复核时未找到，可能已经移动或发生变化；没有建立路径归属，也不能据此判断可删除。"
              : '基于 Windows 安装来源记录与本次扫描的文件身份核验。本视图只读，不会修改或清理文件。"待确认"不等于可安全删除。'}
          </p>
          {subject.hasStaleInstallation && <p className="status-tag stale-tag">安装位置未找到。</p>}
          {subject.isIncomplete && <p className="status-tag incomplete-tag">来源信息不完整。</p>}
        </div>
      </div>

      {/* 路径归属分页列表 */}
      <section
        className="storage-explanation-details"
        aria-label={`${subject.displayName} 路径归属列表`}
        aria-busy={detailsLoading}
      >
        <h3>路径归属详情</h3>

        {detailsError && (
          <div className="map-empty" role="alert">
            {detailsError}
          </div>
        )}

        {!detailsError && assignments.length === 0 && !detailsLoading && (
          <div className="map-empty">当前主体没有可展示的路径归属记录。</div>
        )}

        {assignments.map((assignment, index) => (
          <AssignmentRow key={`${assignment.redactedLocation}-${index}`} assignment={assignment} />
        ))}

        {detailsLoading && (
          <div className="map-empty" role="status">
            正在读取路径归属详情…
          </div>
        )}

        {hasMore && !detailsLoading && (
          <button
            type="button"
            className="load-more-btn"
            onClick={onLoadMore}
            aria-label="加载更多路径归属记录"
          >
            加载更多…
          </button>
        )}
      </section>
      {signatureScope && !subject.hasStaleInstallation && (
        <AppSignaturePanel
          key={`${signatureScope.scanTaskId}:${signatureScope.subjectId}:${signatureScope.catalogGeneration.generation}`}
          scope={signatureScope}
        />
      )}
    </motion.div>
  );
}

// ── 主组件 ─────────────────────────────────────────────────────────────────────

/**
 * AppMapView — M4B WP8 App Map 主体展示。
 *
 * 展示 Windows 应用路径归属 catalog（只读、脱敏）。
 * 当前生产切片核验安装位置、App Paths 和开始菜单缓存目标；尚未接入的来源保持 unavailable。
 */
export function WindowsAppMapView({ taskId }: { taskId: string | null }) {
  // 摘要状态
  const [summary, setSummary] = useState<AppMapSummary | null>(null);
  const [summaryLoading, setSummaryLoading] = useState(false);
  const [summaryError, setSummaryError] = useState<string | null>(null);

  // 选中主体
  const [selectedId, setSelectedId] = useState<string | null>(null);

  // 详情状态
  const [details, setDetails] = useState<AppMapSubjectDetails | null>(null);
  const [detailsLoading, setDetailsLoading] = useState(false);
  const [detailsError, setDetailsError] = useState<string | null>(null);
  const analysisController = useRef<AbortController | null>(null);
  const requestKey = `${taskId}:${selectedId}:${summary?.catalogGeneration.generation}`;
  const currentRequestKey = useRef(requestKey);
  currentRequestKey.current = requestKey;

  // 只消费当前完成态扫描。切换任务会中止等待并丢弃迟到响应。
  useEffect(() => {
    let active = true;
    const controller = new AbortController();
    analysisController.current = controller;
    setSummary(null);
    setSelectedId(null);
    setDetails(null);
    setSummaryError(null);
    setSummaryLoading(!!taskId);
    if (!taskId) return;

    void getAppMapSummary(taskId, controller.signal)
      .then((s) => {
        if (!active || controller.signal.aborted) return;
        setSummary(s);
        setSelectedId(s.subjects[0]?.subjectId ?? null);
      })
      .catch(
        (err: unknown) =>
          active && !controller.signal.aborted && setSummaryError(errorMessage(err)),
      )
      .finally(() => active && setSummaryLoading(false));

    return () => {
      active = false;
      controller.abort();
      if (analysisController.current === controller) analysisController.current = null;
    };
  }, [taskId]);

  // 读取选中主体详情
  useEffect(() => {
    if (!taskId || !selectedId || !summary || summary.scanTaskId !== taskId) return;
    let active = true;
    setDetails(null);
    setDetailsError(null);
    setDetailsLoading(true);

    void getAppMapSubjectDetails(taskId, selectedId, summary.catalogGeneration, 0, 50)
      .then((d) => active && setDetails(d))
      .catch((err: unknown) => active && setDetailsError(errorMessage(err)))
      .finally(() => active && setDetailsLoading(false));

    return () => {
      active = false;
    };
  }, [selectedId, summary, taskId]);

  // 追加下一页
  const handleLoadMore = useCallback(() => {
    if (!taskId || !selectedId || !summary || !details || detailsLoading) return;
    const nextOffset = details.assignments.length;
    const startedKey = requestKey;
    setDetailsLoading(true);

    void getAppMapSubjectDetails(taskId, selectedId, summary.catalogGeneration, nextOffset, 50)
      .then((d) => {
        if (currentRequestKey.current !== startedKey) return;
        setDetails((prev) =>
          prev
            ? {
                ...d,
                assignments: [...prev.assignments, ...d.assignments],
              }
            : d,
        );
      })
      .catch(
        (err: unknown) =>
          currentRequestKey.current === startedKey && setDetailsError(errorMessage(err)),
      )
      .finally(() => currentRequestKey.current === startedKey && setDetailsLoading(false));
  }, [selectedId, summary, details, detailsLoading, requestKey, taskId]);

  // 选中主体对象
  const selected = useMemo(
    () => summary?.subjects.find((s) => s.subjectId === selectedId) ?? null,
    [summary, selectedId],
  );

  // Catalog 状态标注
  const statusBadge = summary
    ? catalogStatusBadge(summary.catalogStatus, summary.unavailableOptionalSources)
    : null;

  if (!taskId)
    return (
      <section className="analysis-empty" role="status">
        <h2>Windows 应用</h2>
        <p>完成一次真实扫描后，可查看此范围的应用关联。</p>
        <p className="analysis-scope">实验功能 · 只读 · 路径已隐藏</p>
      </section>
    );
  if (summary && summary.scanTaskId !== taskId)
    return (
      <div className="map-empty" role="status">
        正在读取新扫描的应用说明…
      </div>
    );

  return (
    <div className="app-map-layout">
      {/* 左侧：应用列表 */}
      <aside className="app-list-panel">
        <div className="panel-label">
          <span>安装记录</span>
          <span>{summary ? `${summary.subjects.length} 条安装记录` : "—"}</span>
        </div>

        {/* Catalog 状态警告 */}
        {statusBadge && (
          <div className="catalog-status-badge" role="status">
            {statusBadge}
          </div>
        )}
        {summary && (
          <details className="catalog-source-details">
            <summary>判断依据与来源状态</summary>
            <ul>
              {summary.sourceStates.map((source) => (
                <li key={source.source}>
                  {source.source}：
                  {source.state === "ready"
                    ? "已读取"
                    : source.state === "partial"
                      ? "部分读取"
                      : source.state === "cancelled"
                        ? "已取消"
                        : "暂不可用"}
                  {source.issueCount > 0 && `（记录 ${source.issueCount} 项读取问题）`}
                </li>
              ))}
            </ul>
          </details>
        )}

        {/* 统计信息 */}
        {summary && (
          <div className="catalog-stats" aria-label="Catalog 统计">
            {summary.unknownPathCount > 0 && (
              <span className="stat-item">
                <span className="stat-unknown">{summary.unknownPathCount}</span> 待确认
              </span>
            )}
            {summary.conflictingPathCount > 0 && (
              <span className="stat-item">
                <span className="stat-conflict">{summary.conflictingPathCount}</span> 冲突
              </span>
            )}
          </div>
        )}

        <div className="app-list-scroll" role="group" aria-label="安装记录列表">
          {summaryLoading && (
            <div className="map-empty" aria-live="polite">
              正在核验 Windows 安装位置…
              <button
                type="button"
                onClick={() => {
                  const controller = analysisController.current;
                  controller?.abort();
                  setSummary(null);
                  setSummaryLoading(false);
                  setSummaryError("正在发送停止请求。空间地图仍可查看。");
                  void cancelAppMapAnalysis(taskId)
                    .then((requested) => {
                      if (analysisController.current === controller) {
                        setSummaryError(
                          requested
                            ? "已请求停止分析；正在进行的系统读取可能需要一段时间才能结束。空间地图仍可查看。"
                            : "当前扫描没有正在运行的应用分析。空间地图仍可查看。",
                        );
                      }
                    })
                    .catch(() => {
                      if (analysisController.current === controller) {
                        setSummaryError(
                          "未能确认停止请求，后台分析可能仍在运行。空间地图仍可查看。",
                        );
                      }
                    });
                }}
              >
                停止分析
              </button>
            </div>
          )}
          {summaryError && <p className="small-empty">安装记录尚未加载。</p>}
          {summary?.subjects.map((subject) => (
            <SubjectRow
              key={subject.subjectId}
              subject={subject}
              selected={selectedId === subject.subjectId}
              onClick={() => {
                setSelectedId(subject.subjectId);
                setDetails(null);
              }}
            />
          ))}
          {summary && summary.subjects.length === 0 && !summaryLoading && (
            <div className="map-empty">
              此扫描范围尚未建立可确认的安装位置关联。目录仍可在空间地图查看。
            </div>
          )}
        </div>

        <div className="sidebar-note">
          <ShieldIcon size={14} />
          <span>只展示脱敏、只读的应用关联；不提供删除或清理建议。"待确认"不等于可安全删除。</span>
        </div>
      </aside>

      {/* 右侧：主体详情 */}
      <section className="app-map-stage" tabIndex={0} aria-label="应用关联详情">
        <header className="app-map-hero">
          <div className="app-identity">
            <div>
              <h2>{selected ? selected.displayName : "Windows 应用"}</h2>
              <p>
                {selected
                  ? `判断依据：${selected.sources.join("、")}`
                  : "只展示与当前扫描范围建立了安装位置关联的应用。其他内容仍可在空间地图查看。"}
              </p>
              <p className="analysis-scope">实验功能 · 只读 · 路径已隐藏</p>
            </div>
          </div>
          <div className="app-total">
            <span>来源状态</span>
            <strong>
              {(summary &&
                { ready: "已读取", partial: "部分来源", unavailable: "暂不可用" }[
                  summary.catalogStatus
                ]) ??
                (summaryError ? "不可用" : summaryLoading ? "读取中" : "—")}
            </strong>
            <small>
              {summary
                ? `${summary.totalPathAssignmentCount} 处安装位置关联`
                : summaryError
                  ? "空间地图仍可查看"
                  : "等待加载"}
            </small>
          </div>
        </header>

        {summaryError && (
          <div className="analysis-state" role="alert">
            <h3>暂时无法显示应用关联</h3>
            <p>{summaryError}</p>
          </div>
        )}

        {/* 主体详情或空状态 */}
        {selected && summary ? (
          <SubjectDetailPanel
            signatureScope={
              summary.sourceStates.some(
                (s) => s.source === "embedded-signature-on-demand" && s.state === "ready",
              )
                ? {
                    scanTaskId: taskId,
                    subjectId: selected.subjectId,
                    catalogGeneration: summary.catalogGeneration,
                  }
                : null
            }
            subject={selected}
            details={details}
            detailsLoading={detailsLoading}
            detailsError={detailsError}
            generation={summary.catalogGeneration}
            onLoadMore={handleLoadMore}
          />
        ) : (
          !summaryLoading &&
          !summaryError && (
            <div className="map-empty">
              {summary?.subjects.length === 0
                ? "此扫描范围尚未建立可确认的安装位置关联。目录仍可在空间地图查看。"
                : "正在加载…"}
            </div>
          )
        )}
      </section>
    </div>
  );
}

/** Both subject families stay available without changing the frozen M4A protocol. */
export function AppMapView({
  taskId,
  windowsAvailable = false,
  workflowAvailable = true,
}: {
  taskId: string | null;
  windowsAvailable?: boolean;
  workflowAvailable?: boolean;
}) {
  const [view, setView] = useState<"windows" | "workflow">("windows");
  const showWindows = windowsAvailable && (view === "windows" || !workflowAvailable);
  return (
    <div className="app-map-container">
      {windowsAvailable && workflowAvailable && (
        <div className="app-map-navigation" role="group" aria-label="应用与工作流说明">
          <button type="button" aria-pressed={showWindows} onClick={() => setView("windows")}>
            Windows 应用
          </button>
          <button type="button" aria-pressed={!showWindows} onClick={() => setView("workflow")}>
            项目与工作流
          </button>
        </div>
      )}
      {showWindows ? (
        <WindowsAppMapView key={taskId} taskId={taskId} />
      ) : (
        <StorageExplanationView key={taskId} taskId={taskId} />
      )}
    </div>
  );
}
