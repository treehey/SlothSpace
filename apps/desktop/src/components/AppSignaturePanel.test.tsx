import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { AppSignaturePanel } from "./AppSignaturePanel";
import type { SignatureResult } from "../lib/signatureClient";
const client = vi.hoisted(() => ({ list: vi.fn(), probe: vi.fn(), cancel: vi.fn() }));
vi.mock("../lib/signatureClient", () => ({
  listSignatureFiles: client.list,
  probeSignature: client.probe,
  cancelSignature: client.cancel,
}));
const scope = {
  scanTaskId: "scan-1",
  subjectId: "application:1",
  catalogGeneration: { generation: "7" },
};
it("accepts backend cancellation before native preparation without inventing a trust result", async () => {
  client.probe.mockRejectedValue({ code: "app-signature-cancelled" });
  render(<AppSignaturePanel scope={scope} />);
  fireEvent.click(await screen.findByRole("button", { name: /查询签名/ }));
  expect(await screen.findByText("已取消")).toBeInTheDocument();
  expect(screen.queryByText("本地策略接受（未检查吊销）")).not.toBeInTheDocument();
});
beforeEach(() => {
  vi.clearAllMocks();
  client.list.mockResolvedValue({
    ...scope,
    files: [{ nodeId: "2", fileName: "app.exe", logicalBytes: "1024" }],
    hasMore: false,
  });
  client.cancel.mockResolvedValue(undefined);
});
it("queries only after explicit activation and labels local policy limitations", async () => {
  client.probe.mockResolvedValue({
    ...scope,
    nodeId: "2",
    requestId: "r",
    status: "acceptedLocalPolicy",
    publisherOrganization: "Example Software Ltd.",
  });
  render(<AppSignaturePanel scope={scope} />);
  const button = await screen.findByRole("button", { name: /查询签名/ });
  expect(client.probe).not.toHaveBeenCalled();
  fireEvent.click(button);
  expect(await screen.findByText("本地策略接受（未检查吊销）")).toBeInTheDocument();
  expect(screen.getByText("签名证书组织：Example Software Ltd.")).toBeInTheDocument();
  expect(screen.getByRole("status", { name: "app.exe 签名查询结果" })).toHaveTextContent(
    "Example Software Ltd.",
  );
  expect(screen.queryByRole("button", { name: /删除|卸载|清理/ })).not.toBeInTheDocument();
});
it("keeps cancellation pending until the worker returns", async () => {
  let resolve!: (result: SignatureResult) => void;
  client.probe.mockImplementation(
    () =>
      new Promise<SignatureResult>((r) => {
        resolve = r;
      }),
  );
  render(<AppSignaturePanel scope={scope} />);
  fireEvent.click(await screen.findByRole("button", { name: /查询签名/ }));
  fireEvent.click(await screen.findByRole("button", { name: "取消查询" }));
  expect(screen.getByRole("button", { name: "等待查询退出…" })).toBeDisabled();
  await act(async () =>
    resolve({
      ...scope,
      nodeId: "2",
      requestId: "r",
      status: "cancelled",
      publisherOrganization: null,
    }),
  );
  expect(await screen.findByText("已取消")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /查询签名/ })).toBeEnabled();
});
it("cancels the exact request on unmount and ignores late results", async () => {
  let resolve!: (result: SignatureResult) => void;
  client.probe.mockImplementation(
    () =>
      new Promise<SignatureResult>((r) => {
        resolve = r;
      }),
  );
  const view = render(<AppSignaturePanel scope={scope} />);
  fireEvent.click(await screen.findByRole("button", { name: /查询签名/ }));
  view.unmount();
  await waitFor(() => expect(client.cancel).toHaveBeenCalledWith(scope, expect.any(String)));
  await act(async () =>
    resolve({
      ...scope,
      nodeId: "2",
      requestId: "r",
      status: "acceptedLocalPolicy",
      publisherOrganization: "Example Software Ltd.",
    }),
  );
  expect(screen.queryByText("本地策略接受（未检查吊销）")).not.toBeInTheDocument();
});
it("keeps accepted status separate from unavailable organization metadata", async () => {
  client.probe.mockResolvedValue({
    ...scope,
    nodeId: "2",
    requestId: "r",
    status: "acceptedLocalPolicy",
    publisherOrganization: null,
  });
  render(<AppSignaturePanel scope={scope} />);
  fireEvent.click(await screen.findByRole("button", { name: /查询签名/ }));
  expect(await screen.findByText("本地策略接受（未检查吊销）")).toBeInTheDocument();
  expect(screen.getByText("签名证书组织：未提供可展示信息")).toBeInTheDocument();
});
