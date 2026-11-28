import { useEffect, useRef, useState } from "react";
import {
  cancelSignature,
  listSignatureFiles,
  probeSignature,
  type SignatureFiles,
  type SignatureScope,
  type SignatureStatus,
  type SignatureResult,
} from "../lib/signatureClient";
import { formatDecimalBytes } from "../lib/format";

const labels: Record<SignatureStatus, string> = {
  acceptedLocalPolicy: "本地策略接受（未检查吊销）",
  noEmbeddedSignature: "未发现嵌入签名（未查询目录签名）",
  digestMismatch: "签名摘要与文件不符",
  expired: "证书时间验证未通过",
  untrustedChain: "本地信任链未通过",
  rejected: "本地策略拒绝",
  indeterminate: "无法确定验证结果",
  cancelled: "已取消",
  budget: "本次查询预算已用尽，请重新扫描后查询",
  changed: "文件已变化，请重新扫描",
  unavailable: "文件不可读取或正在被写入",
  ineligible: "此文件不在本轮验证范围",
};
export function AppSignaturePanel({ scope }: { scope: SignatureScope }) {
  const [files, setFiles] = useState<SignatureFiles | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [results, setResults] = useState<
    Record<string, Pick<SignatureResult, "status" | "publisherOrganization">>
  >({});
  const [pending, setPending] = useState<string | null>(null);
  const [stopping, setStopping] = useState(false);
  const active = useRef(true);
  const request = useRef<string | null>(null);
  const cancelRequested = useRef(false);
  const {
    scanTaskId,
    subjectId,
    catalogGeneration: { generation },
  } = scope;
  useEffect(() => {
    active.current = true;
    const boundScope = { scanTaskId, subjectId, catalogGeneration: { generation } };
    let loading = true;
    void listSignatureFiles(boundScope)
      .then((value) => {
        if (loading && active.current) setFiles(value);
      })
      .catch(() => {
        if (loading && active.current) setError("无法读取可验证文件，请重新打开应用详情。");
      });
    return () => {
      active.current = false;
      loading = false;
      if (request.current) void cancelSignature(boundScope, request.current).catch(() => undefined);
    };
  }, [scanTaskId, subjectId, generation]);
  const run = async (nodeId: string) => {
    const id = crypto.randomUUID();
    request.current = id;
    cancelRequested.current = false;
    setPending(nodeId);
    setStopping(false);
    setError(null);
    setResults((prev) => {
      const next = { ...prev };
      delete next[nodeId];
      return next;
    });
    try {
      const result = await probeSignature(scope, nodeId, id);
      if (active.current && request.current === id)
        setResults((prev) => ({
          ...prev,
          [nodeId]: { status: result.status, publisherOrganization: result.publisherOrganization },
        }));
    } catch (error: unknown) {
      if (
        active.current &&
        typeof error === "object" &&
        error !== null &&
        "code" in error &&
        error.code === "app-signature-cancelled"
      )
        setResults((prev) => ({
          ...prev,
          [nodeId]: { status: "cancelled", publisherOrganization: null },
        }));
      else if (active.current)
        setError(
          cancelRequested.current
            ? "已请求取消，但查询未返回可验证结果。请稍后重新读取。"
            : "查询未完成，可能有另一项查询仍在退出；请稍后重试。",
        );
    } finally {
      if (active.current && request.current === id) {
        request.current = null;
        setPending(null);
        setStopping(false);
      }
    }
  };
  const cancel = () => {
    if (!request.current) return;
    cancelRequested.current = true;
    setStopping(true);
    void cancelSignature(scope, request.current).catch(() => {
      if (active.current) setError("取消请求未送达，正在等待查询返回。");
    });
  };
  return (
    <section className="app-signature-panel" aria-label="文件签名查询" aria-busy={!!pending}>
      <h3>文件签名 · 按需查询</h3>
      <p>
        仅验证所选文件的嵌入签名，使用本地缓存，不联网检查吊销。结果不代表整个应用可信、独占归属或可安全删除。
        证书组织名仅作来源说明，不作为应用身份。
      </p>
      {error && <p role="alert">{error}</p>}
      {!files && !error && <p role="status">正在读取可验证文件…</p>}
      {files?.files.length === 0 && (
        <p>
          本次扫描没有此安装位置下可验证的普通可执行文件；冲突、共享、变化或超过 64 MiB
          的文件不列入。
        </p>
      )}
      {files?.hasMore && <p>仅列出本次扫描中的前 20 个合格文件。</p>}
      <ul className="app-signature-files">
        {files?.files.map((file) => (
          <li key={file.nodeId}>
            <div>
              <strong>{file.fileName}</strong>
              <small>
                节点 {file.nodeId} · {formatDecimalBytes(file.logicalBytes)}
              </small>
              {results[file.nodeId] && (
                <div role="status" aria-label={`${file.fileName} 签名查询结果`} aria-atomic="true">
                  <p>{labels[results[file.nodeId]?.status ?? "indeterminate"]}</p>
                  {results[file.nodeId]?.status === "acceptedLocalPolicy" && (
                    <p>
                      签名证书组织：
                      {results[file.nodeId]?.publisherOrganization ?? "未提供可展示信息"}
                    </p>
                  )}
                </div>
              )}
            </div>
            {pending === file.nodeId ? (
              <button type="button" className="load-more-btn" onClick={cancel} disabled={stopping}>
                {stopping ? "等待查询退出…" : "取消查询"}
              </button>
            ) : (
              <button
                type="button"
                className="load-more-btn"
                disabled={!!pending}
                onClick={() => void run(file.nodeId)}
              >
                查询签名
                <span className="sr-only">
                  ：{file.fileName}，节点 {file.nodeId}
                </span>
              </button>
            )}
          </li>
        ))}
      </ul>
      <p role="status">
        {pending
          ? stopping
            ? "已请求取消，原生验证返回后结束。"
            : "正在验证所选文件…"
          : Object.keys(results).length
            ? "签名查询已结束。结果仅描述查询时的文件。"
            : files?.files.length
              ? "选择文件后开始验证。"
              : "尚未执行签名验证。"}
      </p>
    </section>
  );
}
