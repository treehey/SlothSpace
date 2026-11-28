import type { FileNode, ViewMode } from "@slothspace/shared-types";

/**
 * 空间地图与范围占比条共享的低饱和度自然矿物色板（遵循 BRAND.md 鼠尾草绿、暖琥珀、雾蓝、浅苔绿与板岩灰基调）。
 * 只读真实扫描中颜色仅区分目录/扩展名簇与读取完整性，不代表风险或清理建议。
 */
export const SPATIAL_PALETTES = {
  dark: {
    application: "#487c65",
    cache: "#bd8348",
    "user-data": "#5c7399",
    system: "#55606a",
    ordinary: "#63805c",
    unknown: "#636864",
    recent: "#c98a4b",
    month: "#7f8859",
    old: "#526a78",
  },
  light: {
    application: "#659b80",
    cache: "#cf9559",
    "user-data": "#7c90b4",
    system: "#7b868e",
    ordinary: "#829d79",
    unknown: "#8b908b",
    recent: "#d49456",
    month: "#9ca370",
    old: "#718a99",
  },
} as const;

const DIRECTORY_TONES = {
  dark: ["#487a63", "#46757b", "#516e89", "#657b56", "#836c52", "#686485"],
  light: ["#6a9c83", "#68969c", "#7490ab", "#869c77", "#a48c70", "#8985a6"],
} as const;

const APP_OWNER_COLORS = ["#568870", "#bc824e", "#6b79a3", "#7b9162", "#8e6d74", "#54798c"];

const EXTENSION_GROUPS: { extensions: Set<string>; dark: string; light: string }[] = [
  {
    extensions: new Set(["jpg", "jpeg", "png", "gif", "webp", "svg", "raw", "heic", "avif", "ico"]),
    dark: "#74668d",
    light: "#9587ae",
  },
  {
    extensions: new Set(["mp4", "mkv", "mov", "avi", "webm", "m4v", "ts"]),
    dark: "#496f86",
    light: "#6e93aa",
  },
  {
    extensions: new Set(["mp3", "wav", "flac", "aac", "ogg", "m4a"]),
    dark: "#497b76",
    light: "#6d9f9a",
  },
  {
    extensions: new Set(["zip", "7z", "rar", "tar", "gz", "xz", "zst", "iso", "vhdx", "vmdk"]),
    dark: "#967149",
    light: "#b58f65",
  },
  {
    extensions: new Set(["doc", "docx", "pdf", "txt", "md", "xls", "xlsx", "ppt", "pptx", "csv"]),
    dark: "#7d7451",
    light: "#9e946f",
  },
  {
    extensions: new Set(["exe", "dll", "msi", "sys", "com", "pdb", "lib", "pak", "asar"]),
    dark: "#7c5d63",
    light: "#9d7d83",
  },
  {
    extensions: new Set(["rs", "ts", "tsx", "js", "py", "go", "c", "cpp", "h", "json", "toml"]),
    dark: "#4d786a",
    light: "#709b8d",
  },
];

function stableHash(input: string): number {
  let hash = 2166136261;
  for (let i = 0; i < input.length; i += 1) {
    hash ^= input.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return Math.abs(hash | 0);
}

function typeColor(node: FileNode, light: boolean): string {
  if (node.kind === "aggregate") return light ? "#87928d" : "#555f5b";
  if (node.kind === "directory") {
    const tones = light ? DIRECTORY_TONES.light : DIRECTORY_TONES.dark;
    return tones[stableHash(node.name || node.id) % tones.length] ?? tones[0]!;
  }
  if (node.kind === "link") return light ? "#8b9298" : "#5e666d";
  const extension = node.extension?.toLocaleLowerCase().replace(/^\./, "") ?? "";
  const group = EXTENSION_GROUPS.find((candidate) => candidate.extensions.has(extension));
  return group ? (light ? group.light : group.dark) : light ? "#879088" : "#616a63";
}

export function spatialColorFor(
  node: FileNode,
  mode: ViewMode,
  light: boolean,
  realReadOnly: boolean,
): string {
  const palette = light ? SPATIAL_PALETTES.light : SPATIAL_PALETTES.dark;
  if (node.scanState !== "complete") return light ? "#a3a8a5" : "#4a4f4d";
  if (mode === "type") return realReadOnly ? typeColor(node, light) : palette[node.category];
  if (mode === "owner") {
    if (!node.application) return palette.unknown;
    return APP_OWNER_COLORS[stableHash(node.application) % APP_OWNER_COLORS.length]!;
  }
  if (!node.modifiedAt) return palette.old;
  const days = (Date.now() - new Date(node.modifiedAt).getTime()) / 86_400_000;
  return days < 8 ? palette.recent : days < 90 ? palette.month : palette.old;
}
