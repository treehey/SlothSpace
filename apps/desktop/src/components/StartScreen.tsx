import { useEffect, useRef, type PointerEvent as ReactPointerEvent } from "react";
import { motion, useReducedMotion } from "motion/react";
import { BrandMark } from "./BrandMark";
import {
  ArrowLeftIcon,
  FolderIcon,
  HardDriveIcon,
  MapIcon,
  MoonIcon,
  PlayIcon,
  ShieldIcon,
  SunIcon,
} from "./Icons";
import { formatDecimalBytes } from "../lib/format";
import { useI18n } from "../lib/i18n";
import {
  cancelScan,
  createScanAttemptId,
  listScanRoots,
  nativeScanAvailable,
  pickAndStartScan,
  startVolumeScan,
} from "../lib/scanClient";
import { useAppStore } from "../store/appStore";

const errorMessage = (error: unknown, fallback = "Windows 扫描服务暂时不可用。") => {
  if (error instanceof Error) return error.message;
  if (typeof error === "object" && error !== null && "message" in error) {
    const message = (error as { message?: unknown }).message;
    if (typeof message === "string") return message;
  }
  return fallback;
};

const usagePercent = (total: string | null, available: string | null) => {
  if (total === null || available === null || total === "0") return null;
  const totalBytes = BigInt(total);
  const usedBytes = totalBytes > BigInt(available) ? totalBytes - BigInt(available) : 0n;
  return Number((usedBytes * 100n) / totalBytes);
};

export function StartScreen() {
  const reducedBySystem = useReducedMotion();
  const state = useAppStore();
  const native = nativeScanAvailable();
  const realScanDialogRef = useRef<HTMLDivElement>(null);
  const syntheticDialogRef = useRef<HTMLDivElement>(null);
  const realScanDialogFocusedRef = useRef(false);
  const syntheticDialogWasOpenRef = useRef(false);
  const lastScanTriggerRef = useRef<HTMLButtonElement | null>(null);

  const t = useI18n(state.locale);

  useEffect(() => {
    if (state.volumeLoadState !== "idle") return;
    if (!native) {
      state.setVolumesUnavailable(t.browserPreviewNote);
      return;
    }
    state.setVolumesLoading();
    void listScanRoots()
      .then(state.setVolumes)
      .catch((error: unknown) => state.setVolumesFailed(errorMessage(error, t.serviceUnavailable)));
  }, [
    native,
    state.setVolumes,
    state.setVolumesFailed,
    state.setVolumesLoading,
    state.setVolumesUnavailable,
    state.volumeLoadState,
    t.browserPreviewNote,
    t.serviceUnavailable,
  ]);

  useEffect(() => {
    if (!state.scanning) return;
    const timer = window.setInterval(() => {
      const next = Math.min(100, useAppStore.getState().scanProgress + 4);
      state.setScanProgress(next);
      if (next >= 100) {
        window.clearInterval(timer);
        window.setTimeout(state.finishScanSimulation, 180);
      }
    }, 55);
    return () => window.clearInterval(timer);
  }, [state.finishScanSimulation, state.scanning, state.setScanProgress]);

  const chooseFolder = async () => {
    const attemptId = createScanAttemptId();
    if (!state.beginRealScan("picking", attemptId)) return;
    try {
      const response = await pickAndStartScan(attemptId);
      if (!response) {
        state.cancelRealScanSelection(attemptId);
        return;
      }
      state.bindRealTask(attemptId, response.taskId, response.rootLabel, response.rootLabelEscaped);
    } catch (error) {
      state.failRealScanStart(attemptId, errorMessage(error, t.serviceUnavailable));
    }
  };

  const scanVolume = async (volumeId: string) => {
    const attemptId = createScanAttemptId();
    if (!state.beginRealScan("starting", attemptId)) return;
    try {
      const response = await startVolumeScan(volumeId, attemptId);
      state.bindRealTask(attemptId, response.taskId, response.rootLabel, response.rootLabelEscaped);
    } catch (error) {
      state.failRealScanStart(attemptId, errorMessage(error, t.serviceUnavailable));
    }
  };

  const requestCancellation = async () => {
    const { attemptId, taskId } = state.realScan;
    if (!attemptId || !taskId) return;
    state.requestRealScanCancellation();
    try {
      const response = await cancelScan(taskId, attemptId);
      state.resolveRealScanCancellation(response);
    } catch (error) {
      state.reportRealScanCancellationFailure(errorMessage(error, t.serviceUnavailable));
    }
  };

  const reducedMotion = state.reducedMotion || !!reducedBySystem;
  const transition = reducedMotion
    ? { duration: 0 }
    : { duration: 0.24, ease: [0.16, 1, 0.3, 1] as const };
  const realScanActive = !["idle", "completed", "partial", "cancelled", "failed"].includes(
    state.realScan.status,
  );
  const cleanupBlocked = BigInt(state.realScan.lingeringWorkers) > 0n;
  const realScanReady = native && state.scanChannelState === "ready" && !cleanupBlocked;

  const trackCardSpotlight = (event: ReactPointerEvent<HTMLElement>) => {
    if (reducedMotion) return;
    const rect = event.currentTarget.getBoundingClientRect();
    event.currentTarget.style.setProperty("--spot-x", `${event.clientX - rect.left}px`);
    event.currentTarget.style.setProperty("--spot-y", `${event.clientY - rect.top}px`);
  };

  useEffect(() => {
    if (!realScanActive) {
      if (realScanDialogFocusedRef.current) {
        realScanDialogFocusedRef.current = false;
        const trigger = lastScanTriggerRef.current;
        if (state.screen === "start" && trigger?.isConnected) {
          window.requestAnimationFrame(() => trigger.focus());
        }
      }
      return;
    }
    if (state.realScan.status !== "picking" && !realScanDialogFocusedRef.current) {
      realScanDialogRef.current?.focus();
      realScanDialogFocusedRef.current = true;
    }
  }, [realScanActive, state.realScan.status, state.screen]);

  useEffect(() => {
    if (state.scanning && !syntheticDialogWasOpenRef.current) {
      syntheticDialogRef.current?.focus();
    }
    syntheticDialogWasOpenRef.current = state.scanning;
  }, [state.scanning]);

  return (
    <main className="start-screen" data-view="start">
      <div
        className="start-shell"
        inert={state.scanning || realScanActive ? true : undefined}
        aria-hidden={state.scanning || realScanActive ? true : undefined}
      >
        <header className="start-header">
          <div className="brand-lockup">
            <BrandMark size={26} />
            <span className="brand-title">{t.brandName}</span>
          </div>
          <div className="start-header-actions">
            <span className="start-trust-pill">
              <ShieldIcon size={13} /> {t.readOnlyAnalysis}
            </span>
            <button
              className="theme-toggle"
              type="button"
              aria-label={state.theme === "dark" ? t.toggleThemeLight : t.toggleThemeDark}
              onClick={() => state.setTheme(state.theme === "dark" ? "light" : "dark")}
            >
              {state.theme === "dark" ? <SunIcon size={15} /> : <MoonIcon size={15} />}
            </button>
            <button
              className="locale-toggle"
              type="button"
              aria-label="Toggle language"
              onClick={state.toggleLocale}
            >
              {state.locale === "zh" ? "EN" : "中"}
            </button>
          </div>
        </header>

        <div className="start-hub-wrapper">
          <motion.div
            className="start-hub"
            initial={reducedMotion ? false : { opacity: 0, y: 10 }}
            animate={{ opacity: 1, y: 0 }}
            transition={transition}
          >
            <section className="start-hero-band">
              <div className="start-hero">
                <div className="hero-brand-stage" aria-hidden="true">
                  <BrandMark size={68} />
                </div>
                <div className="start-hero-copy">
                  <h1>{t.storageAnalysis}</h1>
                  <p className="start-hero-desc">{t.storageAnalysisDesc}</p>
                </div>
              </div>

              {/* 右侧微缩 Bento 空间雕塑：让首屏一眼传达 Treemap 面积语言 */}
              <div className="start-spatial-sculpture" aria-hidden="true">
                <div className="sculpture-tile tile-primary">
                  <MapIcon size={13} />
                  <strong>Space Map</strong>
                  <span>{state.locale === "zh" ? "NTFS · 本地卷" : "NTFS · Local"}</span>
                </div>
                <div className="sculpture-col">
                  <div className="sculpture-tile tile-secondary">
                    <span>100%</span>
                  </div>
                  <div className="sculpture-subrow">
                    <div className="sculpture-tile tile-warm" />
                    <div className="sculpture-tile tile-cool" />
                  </div>
                </div>
              </div>
            </section>

            {state.volumes.length > 0 && (
              <section className="volume-deck">
                <div className="volume-deck-head">
                  <h2>
                    <HardDriveIcon size={14} /> {t.localDrives}
                  </h2>
                  <span className="volume-count-pill">{t.drivesCount(state.volumes.length)}</span>
                </div>

                <div className={`drive-grid ${state.volumes.length > 1 ? "drive-grid-multi" : ""}`}>
                  {state.volumes.map((volume) => {
                    const percent = usagePercent(volume.totalBytes, volume.availableBytes);
                    const used = (() => {
                      if (!volume.totalBytes || !volume.availableBytes) return null;
                      const total = BigInt(volume.totalBytes);
                      const available = BigInt(volume.availableBytes);
                      return (total > available ? total - available : 0n).toString();
                    })();
                    const free = (() => {
                      if (!volume.availableBytes) return null;
                      return formatDecimalBytes(volume.availableBytes);
                    })();
                    return (
                      <button
                        key={volume.id}
                        className="drive-card"
                        type="button"
                        disabled={!volume.isReady || !realScanReady || realScanActive}
                        onPointerMove={trackCardSpotlight}
                        onClick={(event) => {
                          lastScanTriggerRef.current = event.currentTarget;
                          void scanVolume(volume.id);
                        }}
                      >
                        <div className="drive-topline">
                          <span className="drive-letter">
                            {volume.rootLabel}
                            <i
                              className={`drive-led ${volume.isReady ? "is-ready" : "is-offline"}`}
                              aria-hidden="true"
                            />
                          </span>
                          <div className="drive-info">
                            <span className="drive-name">{volume.displayName}</span>
                            <span className="drive-fs">
                              {volume.filesystem ?? (state.locale === "zh" ? "未知" : "Unknown")} ·{" "}
                              {volume.isReady
                                ? state.locale === "zh"
                                  ? "就绪"
                                  : "Ready"
                                : state.locale === "zh"
                                  ? "不可用"
                                  : "Unavailable"}
                            </span>
                          </div>
                        </div>

                        <div className="drive-usage">
                          <strong>{formatDecimalBytes(used)}</strong>
                          <span>/ {formatDecimalBytes(volume.totalBytes)}</span>
                        </div>

                        <div
                          className={`drive-track ${percent !== null && percent >= 90 ? "critical" : percent !== null && percent >= 80 ? "warn" : ""}`}
                        >
                          <span style={{ width: `${percent ?? 0}%` }} />
                        </div>

                        <div className="drive-meta">
                          <span>
                            {percent === null ? t.unknownCapacity : t.usedPercent(percent)}
                          </span>
                          {free && <span className="drive-free-pill">{t.freeBadge(free)}</span>}
                        </div>
                        <span className="drive-action-pill">
                          {t.scanDrive} <ArrowLeftIcon size={13} className="drive-arrow" />
                        </span>
                      </button>
                    );
                  })}
                </div>
              </section>
            )}

            <div className="quick-actions-bar">
              <button
                className="action-pill primary-action-pill"
                type="button"
                disabled={!realScanReady || realScanActive}
                onClick={(event) => {
                  lastScanTriggerRef.current = event.currentTarget;
                  void chooseFolder();
                }}
              >
                <FolderIcon size={15} /> {t.selectFolder}
              </button>

              <button
                className="action-pill secondary-action-pill"
                type="button"
                onClick={state.enterWorkspace}
              >
                <PlayIcon size={13} /> {t.openSampleMap}
              </button>
            </div>

            {state.volumeLoadState === "loading" && (
              <div className="start-inline-state" role="status">
                {t.loadingVolumes}
              </div>
            )}
            {native && state.scanChannelState === "connecting" && (
              <div className="start-inline-state" role="status">
                {t.connectingChannel}
              </div>
            )}
            {native && state.scanChannelState === "failed" && (
              <div className="start-inline-state scan-error" role="alert">
                {state.scanChannelMessage ?? t.channelFailed}
              </div>
            )}
            {state.realScan.status === "failed" && (
              <div className="start-inline-state scan-error" role="alert">
                {state.realScan.protocolError ?? state.realScan.message ?? t.scanFailedTitle}
              </div>
            )}
            {state.realScan.status === "failed" && state.realScan.issues[0] && (
              <div className="start-scan-issue" role="status">
                <strong>
                  {t.scanIssues[state.realScan.issues[0].kind] ?? state.realScan.issues[0].kind}
                </strong>
                <code>{state.realScan.issues[0].displayPath}</code>
                <span>
                  {state.realScan.issues[0].detail}
                  {state.realScan.issues[0].platformCode === null
                    ? ""
                    : ` · Win32 ${state.realScan.issues[0].platformCode}`}
                </span>
              </div>
            )}
            {state.realScan.status === "cancelled" && (
              <div className="start-inline-state" role="status">
                {state.realScan.message ?? t.scanCancelledNote}
              </div>
            )}
            {cleanupBlocked && (
              <div className="start-inline-state scan-error" role="alert">
                {t.lingeringWorkersWarning(String(state.realScan.lingeringWorkers))}
              </div>
            )}
          </motion.div>
        </div>
      </div>

      {state.scanning && (
        <div
          className="scan-simulation"
          role="dialog"
          aria-modal="true"
          aria-label={t.syntheticModalAria}
        >
          <div ref={syntheticDialogRef} className="scan-modal" tabIndex={-1}>
            <div className="scan-orbit">
              <span className="scan-orbit-ring" aria-hidden="true" />
              <BrandMark size={58} />
            </div>
            <h2>{t.syntheticScanningTitle}</h2>
            <p>{t.syntheticScanningDesc}</p>
            <div className="scan-progress">
              <span style={{ transform: `scaleX(${state.scanProgress / 100})` }} />
            </div>
            <div className="scan-numbers">
              <strong>{state.scanProgress}%</strong>
              <span>
                {t.syntheticNodeCount(
                  Math.round(state.scanProgress * 128.4).toLocaleString(
                    state.locale === "zh" ? "zh-CN" : "en-US",
                  ),
                )}
              </span>
            </div>
            <button
              className="quiet-button"
              type="button"
              onClick={() => useAppStore.setState({ scanning: false, scanProgress: 0 })}
            >
              {t.cancel}
            </button>
          </div>
        </div>
      )}

      {realScanActive && state.screen === "start" && (
        <div
          className="scan-simulation"
          role="dialog"
          aria-modal="true"
          aria-label={t.realScanBadge}
        >
          <div
            ref={realScanDialogRef}
            className="scan-modal"
            tabIndex={-1}
            aria-describedby="real-scan-description"
          >
            <div className="scan-orbit">
              <span className="scan-orbit-ring" aria-hidden="true" />
              <BrandMark size={58} />
            </div>
            <h2 aria-live="polite" aria-atomic="true">
              {t.scanStatuses[state.realScan.status] ?? t.scanStatuses.idle}
            </h2>
            <p id="real-scan-description" className="scan-path-capsule">
              {state.realScan.currentDisplayPath ?? state.realScan.rootLabel ?? t.windowsPickerNote}
            </p>
            {state.realScan.rootLabelEscaped && <p role="status">{t.invalidUtf16Note}</p>}

            <div className="scan-progress real-scan-progress">
              <span
                className={`scan-progress-bar ${
                  state.realScan.status === "preparing"
                    ? "stage-preparing"
                    : state.realScan.status === "aggregating"
                      ? "stage-aggregating"
                      : "stage-enumerating"
                }`}
              />
            </div>

            <div className="scan-numbers">
              <strong>
                {BigInt(state.realScan.entriesSeen).toLocaleString(
                  state.locale === "zh" ? "zh-CN" : "en-US",
                )}
              </strong>
              <span>
                {t.observedItems(
                  BigInt(state.realScan.entriesSeen).toLocaleString(
                    state.locale === "zh" ? "zh-CN" : "en-US",
                  ),
                  BigInt(state.realScan.issueCount).toLocaleString(
                    state.locale === "zh" ? "zh-CN" : "en-US",
                  ),
                )}
              </span>
            </div>

            {state.realScan.taskId ? (
              <button
                className="quiet-button scan-cancel-btn"
                type="button"
                disabled={state.realScan.status === "cancel-requested"}
                onClick={requestCancellation}
              >
                {state.realScan.status === "cancel-requested" ? t.cancelling : t.cancelScan}
              </button>
            ) : (
              <span className="scan-dialog-note">{t.windowsPickerNote}</span>
            )}
          </div>
        </div>
      )}
    </main>
  );
}
