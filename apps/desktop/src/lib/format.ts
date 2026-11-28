const units = ["B", "KB", "MB", "GB", "TB"];
const exactUnits = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];

export function formatBytes(bytes: number, signed = false): string {
  const sign = signed && bytes > 0 ? "+" : "";
  if (!Number.isFinite(bytes) || bytes === 0) return "0 B";
  const value = Math.abs(bytes);
  const exponent = Math.min(Math.floor(Math.log(value) / Math.log(1024)), units.length - 1);
  const scaled = bytes / 1024 ** exponent;
  const precision = Math.abs(scaled) >= 100 ? 0 : Math.abs(scaled) >= 10 ? 1 : 2;
  return `${sign}${scaled.toFixed(precision)} ${units[exponent]}`;
}

/** Format a lossless decimal byte count without first converting the source to Number. */
export function formatDecimalBytes(bytes: string | null, locale: "zh" | "en" = "zh"): string {
  if (bytes === null) return locale === "en" ? "Indeterminate" : "无法估算";
  const value = BigInt(bytes);
  if (value === 0n) return "0 B";
  let exponent = 0;
  let divisor = 1n;
  while (exponent < exactUnits.length - 1 && value >= divisor * 1024n) {
    divisor *= 1024n;
    exponent += 1;
  }
  const whole = value / divisor;
  if (exponent === 0) return `${whole.toString()} ${exactUnits[exponent]}`;
  const hundredths = ((value % divisor) * 100n) / divisor;
  const fraction =
    hundredths === 0n ? "" : `.${hundredths.toString().padStart(2, "0").replace(/0$/, "")}`;
  return `${whole.toString()}${fraction} ${exactUnits[exponent]}`;
}

/** Format a lossless signed byte delta without converting through Number. */
export function formatSignedDecimalBytes(bytes: string | null): string {
  if (bytes === null) return "无法核对";
  const value = BigInt(bytes);
  if (value === 0n) return "0 B";
  const sign = value > 0n ? "+" : "−";
  return `${sign}${formatDecimalBytes((value < 0n ? -value : value).toString())}`;
}

export const formatCount = (value: number) => new Intl.NumberFormat("zh-CN").format(value);

export function formatRelativeDate(value: string | null, locale: "zh" | "en" = "zh"): string {
  if (!value) return locale === "en" ? "Unknown date" : "时间未知";
  const date = new Date(value);
  const diffDays = Math.round((Date.now() - date.getTime()) / 86_400_000);
  if (locale === "en") {
    if (diffDays <= 0) return "Today";
    if (diffDays === 1) return "Yesterday";
    if (diffDays < 30) return `${diffDays} days ago`;
    return date.toLocaleDateString("en-US");
  }
  if (diffDays <= 0) return "今天";
  if (diffDays === 1) return "昨天";
  if (diffDays < 30) return `${diffDays} 天前`;
  return date.toLocaleDateString("zh-CN");
}
