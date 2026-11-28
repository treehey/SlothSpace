import { useEffect, useRef, useState } from "react";
import type { FileNode } from "@slothspace/shared-types";
import {
  BasketIcon,
  CheckIcon,
  CopyIcon,
  ExternalIcon,
  FileIcon,
  FolderIcon,
  ShieldIcon,
} from "./Icons";
import { formatBytes, formatDecimalBytes, formatRelativeDate } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { useAppStore } from "../store/appStore";
import { RevealScannedItemButton } from "./RevealScannedItemButton";

const exactBytes = (node: FileNode, metric: "logical" | "allocated"): bigint | null => {
  if (metric === "allocated") {
    if (node.allocatedSizeExact !== undefined && node.allocatedSizeExact !== null) {
      return BigInt(node.allocatedSizeExact);
    }
    return node.allocatedSize === null ? null : BigInt(Math.max(0, Math.trunc(node.allocatedSize)));
  }
  if (node.logicalSizeExact !== undefined) return BigInt(node.logicalSizeExact);
  return BigInt(Math.max(0, Math.trunc(node.logicalSize)));
};

const confidence = (node: FileNode) =>
  node.category === "system"
    ? 100
    : node.application
      ? node.category === "cache"
        ? 92
        : 96
      : node.category === "unknown"
        ? 34
        : 76;

export function DetailsPanel({
  node,
  inBasket,
  onAdd,
  mode = "synthetic",
  scopeTotalBytes = null,
  sizeMetric = "logical",
}: {
  node: FileNode;
  inBasket: boolean;
  onAdd: (node: FileNode) => void;
  mode?: "synthetic" | "m2-readonly" | "m3-cleanup";
  scopeTotalBytes?: bigint | null;
  sizeMetric?: "logical" | "allocated";
}) {
  const readOnly = mode === "m2-readonly";
  const nativeCleanup = mode === "m3-cleanup";
  const evidenceOnly = readOnly || nativeCleanup;
  const blocked =
    node.parentId === null ||
    node.risk === "blocked" ||
    node.scanState !== "complete" ||
    node.kind === "aggregate" ||
    node.category === "user-data" ||
    node.category === "system" ||
    node.category === "unknown";
  const nativeBlocked =
    node.parentId === null ||
    node.risk === "blocked" ||
    node.scanState !== "complete" ||
    node.kind === "aggregate" ||
    node.kind === "link" ||
    node.category === "application" ||
    node.category === "cache" ||
    node.category === "system";
  const nativeBlockReason =
    node.parentId === null
      ? "当前扫描根不能作为清理目标。请展开并选择具体文件或子目录。"
      : node.kind === "link"
        ? "重解析点不会进入 M3 清理预演。"
        : node.scanState !== "complete"
          ? "此项目未被完整观察；请重新扫描后再检查。"
          : nativeBlocked
            ? "此内容类型不属于 M3 的普通回收站操作范围。"
            : "不会立即操作文件；下一步必须在 Cleanup Basket 中查看服务端预演。";
  const locale = useAppStore((state) => state.locale);
  const t = useI18n(locale);
  const score = confidence(node);
  const primary = node.category === "application" ? "预演官方卸载" : t.addToBasket;
  const [copied, setCopied] = useState(false);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    setCopied(false);
    if (copyTimerRef.current !== null) {
      window.clearTimeout(copyTimerRef.current);
      copyTimerRef.current = null;
    }
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
        copyTimerRef.current = null;
      }
    };
  }, [node.id, node.path]);

  const copyPath = async () => {
    try {
      await navigator.clipboard?.writeText(node.path);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      setCopied(true);
      copyTimerRef.current = window.setTimeout(() => {
        setCopied(false);
        copyTimerRef.current = null;
      }, 1600);
    } catch {
      setCopied(false);
    }
  };

  const scopeSharePct = (() => {
    if (scopeTotalBytes === null || scopeTotalBytes <= 0n || node.parentId === null) return null;
    const value = exactBytes(node, sizeMetric);
    if (value === null || value < 0n) return null;
    const tenths = Number((value * 1000n) / scopeTotalBytes);
    return Math.min(100, Math.max(0, tenths / 10));
  })();

  return (
    <aside className="details-panel" data-testid="details-panel">
      <div className="panel-label">
        <span>{t.detailsTitle}</span>
        <span className="panel-mode-pill">
          {readOnly
            ? locale === "zh"
              ? "只读分析"
              : "Read-only analysis"
            : nativeCleanup
              ? locale === "zh"
                ? "M3 安全预演"
                : "M3 Safety Preview"
              : locale === "zh"
                ? "合成预演"
                : "Sample Preview"}
        </span>
      </div>
      <div className="details-scroll">
        <div className="details-title">
          <span className={`inspector-icon-tile category-${node.category}`} aria-hidden="true">
            {node.risk === "blocked" ? (
              <ShieldIcon size={17} />
            ) : node.kind === "directory" ? (
              <FolderIcon size={17} />
            ) : (
              <FileIcon size={17} />
            )}
          </span>
          <div className="details-heading-block">
            <h2>{node.name}</h2>
            <div className="details-path-row">
              <p title={node.path}>{node.path}</p>
              <button
                type="button"
                className={`copy-path-btn ${copied ? "copied" : ""}`}
                aria-label={copied ? t.copiedPath : t.copyPath}
                title={copied ? t.copiedPath : t.copyPath}
                onClick={() => void copyPath()}
              >
                {copied ? <CheckIcon size={12} /> : <CopyIcon size={12} />}
              </button>
            </div>
            {node.displayPathEscaped && <small role="status">{t.pathEscapedNote}</small>}
          </div>
        </div>
        <div className="measure-pair">
          <div>
            <span>{t.logicalSize}</span>
            <strong>
              {node.logicalSizeExact
                ? formatDecimalBytes(node.logicalSizeExact, locale)
                : formatBytes(node.logicalSize)}
            </strong>
          </div>
          <div>
            <span>{t.allocatedSize}</span>
            <strong>
              {node.allocatedSizeExact !== undefined
                ? formatDecimalBytes(node.allocatedSizeExact, locale)
                : node.allocatedSize === null
                  ? t.cannotDetermine
                  : formatBytes(node.allocatedSize)}
            </strong>
          </div>
        </div>
        {scopeSharePct !== null && (
          <div className="details-scope-share">
            <div className="details-scope-share-head">
              <span>{t.scopeShareLabel}</span>
              <strong>
                {scopeSharePct < 0.1 && scopeSharePct > 0
                  ? "<0.1%"
                  : `${scopeSharePct.toFixed(scopeSharePct >= 10 || scopeSharePct === 0 ? 0 : 1)}%`}
              </strong>
            </div>
            <div className="details-scope-track" aria-hidden="true">
              <span
                style={{
                  width: `${Math.max(scopeSharePct > 0 ? 2 : 0, Math.min(100, scopeSharePct))}%`,
                }}
              />
            </div>
          </div>
        )}
        <dl className="details-list">
          <div>
            <dt>{t.filesCount}</dt>
            <dd>{t.itemsCount(node.fileCount)}</dd>
          </div>
          <div>
            <dt>{t.lastModified}</dt>
            <dd>{formatRelativeDate(node.modifiedAt, locale)}</dd>
          </div>
          <div>
            <dt>{t.contentType}</dt>
            <dd>
              {evidenceOnly
                ? node.kind === "directory"
                  ? t.directory
                  : node.kind === "link"
                    ? t.reparsePoint
                    : t.file
                : (t.categories[node.category]?.label ?? node.category)}
            </dd>
          </div>
          <div>
            <dt>{evidenceOnly ? t.scanStatus : t.risk}</dt>
            <dd>
              {evidenceOnly ? (
                (t.sourceStates[node.sourceScanState ?? "metadata-unavailable"] ??
                t.sourceStates["metadata-unavailable"])
              ) : (
                <span className={`risk risk-${node.risk}`}>
                  {node.risk === "blocked"
                    ? t.riskBlocked
                    : node.risk === "high"
                      ? t.riskHigh
                      : node.risk === "medium"
                        ? t.riskMedium
                        : t.riskLow}
                </span>
              )}
            </dd>
          </div>
          {evidenceOnly && node.hardLinkCount !== undefined && (
            <div>
              <dt>{t.hardLinks}</dt>
              <dd>{node.hardLinkCount}</dd>
            </div>
          )}
          {evidenceOnly && node.reparseTag !== undefined && (
            <div>
              <dt>{t.reparseTag}</dt>
              <dd>0x{node.reparseTag.toString(16).toUpperCase()}</dd>
            </div>
          )}
        </dl>

        {!evidenceOnly && (
          <div className="ownership-card">
            <div className="ownership-head">
              <span>{t.ownershipJudgement}</span>
              <strong>{score}%</strong>
            </div>
            <div className="confidence-track">
              <span style={{ width: `${score}%` }} />
            </div>
            <h3>
              {node.application ?? (node.category === "system" ? "Windows" : t.cannotDetermine)}
            </h3>
            <ul>
              {node.application && (
                <li>
                  <span>✓</span>
                  {locale === "zh"
                    ? node.category === "cache"
                      ? "已审核缓存规则匹配"
                      : "安装位置覆盖当前目录"
                    : node.category === "cache"
                      ? "Verified cache rule match"
                      : "Install directory covers path"}
                </li>
              )}
              {node.application && (
                <li>
                  <span>✓</span>
                  {locale === "zh"
                    ? "路径与应用索引一致"
                    : "Path consistent with application index"}
                </li>
              )}
              {!node.application && (
                <li>
                  <span>·</span>
                  {locale === "zh"
                    ? "当前只有路径与内容分类证据"
                    : "Path and content classification evidence only"}
                </li>
              )}
            </ul>
          </div>
        )}

        <div className={`impact-note ${blocked && !nativeCleanup ? "protected" : ""}`}>
          <ShieldIcon size={17} />
          <div>
            <strong>
              {readOnly
                ? t.readOnlyCardTitle
                : nativeCleanup
                  ? locale === "zh"
                    ? "服务端安全预演"
                    : "Server-side Safety Preview"
                  : blocked
                    ? t.spaceGuardActive
                    : locale === "zh"
                      ? "处理影响"
                      : "Impact"}
            </strong>
            <p>
              {readOnly
                ? (t.readOnlyExplanations[node.sourceScanState ?? "default"] ??
                  t.readOnlyExplanations.default)
                : nativeCleanup
                  ? locale === "zh"
                    ? "加入篮子只会发送节点标识。Rust 会在预演和执行前重新核对路径、对象身份与系统保护规则。"
                    : "Adding to basket sends node identifiers only. Rust re-verifies path, identity, and system guard rules."
                  : node.scanState === "link-skipped"
                    ? locale === "zh"
                      ? "该目录是链接，未继续扫描目标。"
                      : "Directory is a link; target was not traversed."
                    : node.scanState === "unavailable"
                      ? locale === "zh"
                        ? "此位置无法访问，大小可能不完整。"
                        : "Location unavailable; size metrics may be incomplete."
                      : (t.categories[node.category]?.desc ?? "")}
            </p>
          </div>
        </div>
      </div>
      {readOnly ? (
        <div className="details-actions">
          <RevealScannedItemButton node={node} />
          <small>{t.readOnlyFooterNote}</small>
        </div>
      ) : nativeCleanup ? (
        <div className="details-actions">
          <small>{nativeBlockReason}</small>
          <button
            type="button"
            className="primary-button"
            disabled={inBasket || nativeBlocked}
            onClick={() => onAdd(node)}
          >
            <BasketIcon size={16} />
            {inBasket
              ? locale === "zh"
                ? "已加入本次预演"
                : "In Preview"
              : nativeBlocked
                ? locale === "zh"
                  ? "不可加入预演"
                  : "Blocked"
                : locale === "zh"
                  ? "加入安全预演"
                  : "Add to Preview"}
          </button>
        </div>
      ) : (
        <div className="details-actions">
          <button type="button" className="secondary-button" disabled>
            <ExternalIcon size={15} /> {locale === "zh" ? "打开位置" : "Open Location"}
          </button>
          <button
            type="button"
            className="primary-button"
            disabled={blocked || inBasket || score < 60}
            onClick={() => onAdd(node)}
          >
            <BasketIcon size={16} />{" "}
            {inBasket
              ? t.inBasket
              : node.category === "user-data"
                ? locale === "zh"
                  ? "默认保留"
                  : "Preserve by Default"
                : blocked
                  ? locale === "zh"
                    ? "不可直接处理"
                    : "Protected"
                  : primary}
          </button>
          <small>
            {locale === "zh"
              ? "原型只生成预演，不会执行文件操作。"
              : "Preview only; no destructive file actions."}
          </small>
        </div>
      )}
    </aside>
  );
}
