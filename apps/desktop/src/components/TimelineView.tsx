import { useMemo } from "react";
import type { FileNode } from "@slothspace/shared-types";
import { compareSnapshots } from "@slothspace/treemap-engine";
import { snapshotAfter, snapshotBefore } from "../data/synthetic";
import { formatBytes } from "../lib/format";
import { TimelineIcon } from "./Icons";
import { TreemapCanvas } from "./TreemapCanvas";

interface Props {
  root: FileNode;
  focus: FileNode;
  selectedId: string | null;
  phase: "before" | "after";
  reducedMotion: boolean;
  onPhase: (phase: "before" | "after") => void;
  onSelect: (node: FileNode) => void;
  onDrill: (node: FileNode) => void;
}

export function TimelineView({
  root,
  focus,
  selectedId,
  phase,
  reducedMotion,
  onPhase,
  onSelect,
  onDrill,
}: Props) {
  const deltas = useMemo(() => compareSnapshots(snapshotBefore.root, snapshotAfter.root), []);
  const changeMap = useMemo(() => new Map(deltas.map((delta) => [delta.nodeId, delta])), [deltas]);
  const growing = deltas
    .filter((item) => item.delta > 0 && item.nodeId !== "root")
    .sort((a, b) => b.delta - a.delta)
    .slice(0, 4);
  const net = snapshotAfter.root.logicalSize - snapshotBefore.root.logicalSize;
  return (
    <div className="timeline-layout">
      <aside className="timeline-rank">
        <div className="panel-label">
          <span>增长最快</span>
          <span>7 天</span>
        </div>
        <div className="rank-summary">
          <span>净变化</span>
          <strong>{formatBytes(net, true)}</strong>
          <small>从 7 月 06 日到今天</small>
        </div>
        <ol>
          {growing.map((delta, index) => (
            <li key={delta.nodeId}>
              <span>{String(index + 1).padStart(2, "0")}</span>
              <div>
                <strong>{delta.name}</strong>
                <small>
                  {formatBytes(delta.before)} → {formatBytes(delta.after)}
                </small>
              </div>
              <em>{formatBytes(delta.delta, true)}</em>
            </li>
          ))}
        </ol>
        <div className="timeline-legend">
          <div>
            <span className="legend-stroke grown" />
            增长
          </div>
          <div>
            <span className="legend-stroke shrunk" />
            缩小
          </div>
          <div>
            <span className="legend-stroke removed" />
            已删除
          </div>
        </div>
      </aside>
      <section className="timeline-stage">
        <header className="timeline-header">
          <div>
            <h2>空间变化回放</h2>
            <p>对比前后快照，直观掌握存储占用增长与收缩。</p>
          </div>
          <div className="snapshot-pair">
            <button
              className={phase === "before" ? "active" : ""}
              type="button"
              onClick={() => onPhase("before")}
            >
              <span>7 月 06 日</span>
              <strong>{formatBytes(snapshotBefore.root.logicalSize)}</strong>
            </button>
            <span className="timeline-bridge">
              <TimelineIcon size={17} />
            </span>
            <button
              className={phase === "after" ? "active" : ""}
              type="button"
              onClick={() => onPhase("after")}
            >
              <span>今天 · 12:42</span>
              <strong>{formatBytes(snapshotAfter.root.logicalSize)}</strong>
            </button>
          </div>
        </header>
        <div className="timeline-canvas">
          <TreemapCanvas
            key={root.id}
            focus={focus}
            mode="type"
            layoutCacheKey={`timeline:${root.id}:${focus.id}`}
            selectedId={selectedId}
            reducedMotion={reducedMotion}
            changes={changeMap}
            onSelect={onSelect}
            onDrill={onDrill}
          />
        </div>
        <div className="timeline-scrubber">
          <button type="button" onClick={() => onPhase("before")} aria-label="显示较早快照" />
          <div className="scrubber-line">
            <span style={{ transform: `scaleX(${phase === "before" ? 0 : 1})` }} />
            <i style={{ left: phase === "before" ? "0%" : "100%" }} />
          </div>
          <button type="button" onClick={() => onPhase("after")} aria-label="显示较新快照" />
        </div>
      </section>
    </div>
  );
}
