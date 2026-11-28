import { useEffect, useState } from "react";
import { motion, useReducedMotion } from "motion/react";
import { ShieldIcon } from "./Icons";
import { formatDecimalBytes } from "../lib/format";
import {
  getStorageExplanationDetails,
  getStorageExplanationSummary,
  type StorageExplanationDetails,
  type StorageExplanationSummary,
  type StorageSubjectSummary,
} from "../lib/storageExplanationClient";

type DetailItem = Record<string, unknown>;

const message = (error: unknown) =>
  error instanceof Error ? error.message : "实验性存储说明暂时不可用。";

const subjectGroups = (summary: StorageExplanationSummary): StorageSubjectSummary[] =>
  summary.state === "ready" ? (summary.payload.subjectGroups as StorageSubjectSummary[]) : [];

const detailsItems = (details: StorageExplanationDetails | null): DetailItem[] =>
  details?.state === "ready" ? (details.payload.items as DetailItem[]) : [];

const consequenceText = (value: unknown) => {
  const consequences = Array.isArray(value) ? value.map(String) : [];
  if (consequences.includes("requires_redownload")) return "可能需要重新下载";
  if (consequences.includes("requires_rebuild")) return "可能需要重新构建";
  if (consequences.includes("contains_user_data")) return "可能包含用户数据";
  if (consequences.includes("regenerable")) return "可能可以重新生成";
  return "后果仍不明确";
};

/** Existing App Map shell, now driven only by the experimental redacted read surface. */
export function StorageExplanationView({ taskId }: { taskId: string | null }) {
  const reduced = useReducedMotion();
  const [summary, setSummary] = useState<StorageExplanationSummary | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [details, setDetails] = useState<StorageExplanationDetails | null>(null);
  const [loading, setLoading] = useState(false);
  const [detailsLoading, setDetailsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    setSummary(null);
    setSelectedId(null);
    setDetails(null);
    setError(null);
    setLoading(false);
    if (!taskId)
      return () => {
        active = false;
      };
    setLoading(true);
    void getStorageExplanationSummary(taskId)
      .then((next) => {
        if (!active) return;
        setSummary(next);
        setSelectedId(subjectGroups(next)[0]?.id ?? null);
      })
      .catch((reason: unknown) => active && setError(message(reason)))
      .finally(() => active && setLoading(false));
    return () => {
      active = false;
    };
  }, [taskId]);

  useEffect(() => {
    let active = true;
    setDetails(null);
    setDetailsLoading(false);
    if (!taskId || !selectedId || summary?.state !== "ready")
      return () => {
        active = false;
      };
    setDetailsLoading(true);
    void getStorageExplanationDetails(taskId, selectedId)
      .then((next) => active && setDetails(next))
      .catch((reason: unknown) => active && setError(message(reason)))
      .finally(() => active && setDetailsLoading(false));
    return () => {
      active = false;
    };
  }, [selectedId, summary?.state, taskId]);

  const groups = summary ? subjectGroups(summary) : [];
  const selected = groups.find((group) => group.id === selectedId) ?? null;
  const items = detailsItems(details);
  const terminalMessage =
    summary?.state === "unavailable" || summary?.state === "failed"
      ? String(summary.payload.message ?? "当前没有可显示的解释结果。")
      : null;

  return (
    <div className="app-map-layout storage-explanation">
      <aside className="app-list-panel">
        <div className="panel-label">
          <span>Storage Explanation · Experimental</span>
          <span>{groups.length} 个主体</span>
        </div>
        <div className="app-list-scroll">
          {groups.map((group) => (
            <button
              className={`app-list-row ${selectedId === group.id ? "selected" : ""}`}
              type="button"
              key={group.id}
              onClick={() => setSelectedId(group.id)}
            >
              <span>
                <strong>{group.displayName}</strong>
                <small>
                  {group.kind} · {group.itemCount} 项关联
                </small>
              </span>
              <em>{formatDecimalBytes(group.associatedLogicalBytes)}</em>
            </button>
          ))}
        </div>
        <div className="sidebar-note">
          <ShieldIcon size={14} />
          <span>只展示脱敏、只读的结构解释；不提供删除或清理建议。</span>
        </div>
      </aside>

      <section
        className="app-map-stage"
        tabIndex={0}
        aria-label="项目与工作流详情"
        aria-busy={loading || detailsLoading}
      >
        <header className="app-map-hero storage-explanation-hero">
          <div className="app-identity">
            <div>
              <h2>项目与工作流</h2>
              <p>解释当前扫描中 pnpm、Cargo 与项目工作流的关联，而不是建议清理。</p>
              <p className="analysis-scope">Experimental · Informational only · Redacted</p>
            </div>
          </div>
          <div className="app-total">
            <span>当前扫描</span>
            <strong>{taskId ?? "等待扫描"}</strong>
            <small>{summary?.state ?? "waiting"}</small>
          </div>
        </header>

        {!taskId && (
          <div className="analysis-state" role="status">
            <h3>还没有可分析的扫描</h3>
            <p>完成一次真实扫描后，可查看范围内的 pnpm、Cargo 与项目工作流说明。</p>
          </div>
        )}

        {(loading || detailsLoading) && (
          <div className="map-empty" role="status">
            正在读取只读语义说明…
          </div>
        )}
        {error && (
          <div className="map-empty" role="alert">
            {error}
          </div>
        )}
        {terminalMessage && (
          <div className="map-empty" role="status">
            {terminalMessage}
          </div>
        )}
        {!loading && !error && summary?.state === "ready" && groups.length === 0 && (
          <div className="map-empty">
            当前扫描中没有找到受支持的 pnpm 或 Cargo 存储结构，或者现有证据不足以可靠归类。
          </div>
        )}
        {selected && summary?.state === "ready" && (
          <motion.div
            className="analysis-content"
            key={selected.id}
            initial={{ opacity: 0, y: reduced ? 0 : 6 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: reduced ? 0 : 0.16 }}
          >
            <div className="artifact-map" aria-label={`${selected.displayName} 内容说明`}>
              <article className="artifact-block artifact-ordinary">
                <div>
                  <h3>关联逻辑大小</h3>
                  <strong>{formatDecimalBytes(selected.associatedLogicalBytes)}</strong>
                  <small>分析所得总容量，主体间可能存在共享</small>
                </div>
              </article>
              <article className="artifact-block artifact-unknown">
                <div>
                  <h3>证据可信度</h3>
                  <strong>{selected.evidenceStatus.relation}</strong>
                  <small>{selected.unknownCount} 项待进一步判定</small>
                </div>
              </article>
              <article className="artifact-block artifact-user-data">
                <div>
                  <h3>数据保护属性</h3>
                  <strong>{selected.hasUserData ? "包含用户数据" : "未发现用户数据标记"}</strong>
                  <small>{selected.sharedItemCount} 项与其他主体共享</small>
                </div>
              </article>
            </div>
            <div className="analysis-note">
              <ShieldIcon size={16} />
              <div>
                <p>
                  基于扫描元数据的只读说明，不会修改或清理文件。未识别项不代表文件异常，默认保留。
                </p>
                <p>
                  冲突：{selected.hasConflict ? "存在" : "无"} · 信息不完整：
                  {selected.hasIncomplete ? "存在" : "无"}
                </p>
              </div>
            </div>
            <section className="storage-explanation-details" aria-label="脱敏主体详情">
              <h3>关联项与判断依据</h3>
              {items.map((item, index) => {
                const references = Array.isArray(item.subjectReferences)
                  ? item.subjectReferences
                  : [];
                const first = references[0] as Record<string, unknown> | undefined;
                const evidence = item.evidence as Record<string, unknown> | undefined;
                const path = item.displayPath as Record<string, unknown> | undefined;
                return (
                  <article key={String(item.id ?? index)} className="storage-explanation-item">
                    <strong>{String(path?.displayPath ?? "<redacted>")}</strong>
                    <span>
                      {String(first?.dataType ?? "unknown")} ·{" "}
                      {String(
                        first?.relations instanceof Array ? first.relations.join(", ") : "unknown",
                      )}
                    </span>
                    <p>{consequenceText(first?.consequences)}</p>
                    <small>
                      {String(evidence?.explanation ?? "当前证据不足以给出更具体的解释。")}
                    </small>
                  </article>
                );
              })}
            </section>
          </motion.div>
        )}
      </section>
    </div>
  );
}
