export const VISUALIZER_LIMITS = {
  targetFrameMs: 16.67,
  maxAnimatedNodes: 240,
  minimumInteractiveArea: 64,
} as const;

export const motionDuration = (reducedMotion: boolean, kind: "micro" | "panel" | "drill") => {
  if (reducedMotion) return 0;
  return { micro: 90, panel: 160, drill: 240 }[kind];
};
