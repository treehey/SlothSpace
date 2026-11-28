export const SPACE_TOKENS = {
  radius: {
    xs: 6,
    small: 9,
    medium: 12,
    large: 16,
    xl: 22,
    pill: 9999,
  },
  motion: {
    micro: 90,
    fast: 160,
    panel: 220,
    drill: 260,
    easing: "cubic-bezier(0.16, 1, 0.3, 1)",
    spring: "cubic-bezier(0.22, 1, 0.36, 1)",
  },
  minWindow: { width: 900, height: 500 },
  elevation: {
    base: "0 1px 2px rgba(0, 0, 0, 0.1), inset 0 1px 0 rgba(255, 255, 255, 0.08)",
    card: "0 14px 34px -8px rgba(0, 0, 0, 0.32), 0 4px 10px -2px rgba(0, 0, 0, 0.16), inset 0 1px 0 rgba(255, 255, 255, 0.09)",
    modal:
      "0 32px 72px -14px rgba(0, 0, 0, 0.54), 0 12px 26px -8px rgba(0, 0, 0, 0.28), inset 0 1px 0 rgba(255, 255, 255, 0.12)",
  },
  palette: {
    sage: "#58b88a",
    emerald: "#3ca675",
    eucalyptus: "#4b8b8b",
    mistBlue: "#5b84a8",
    amber: "#df9b45",
    coral: "#de6d53",
    slate: "#687684",
  },
} as const;

export type SpaceTokens = typeof SPACE_TOKENS;
