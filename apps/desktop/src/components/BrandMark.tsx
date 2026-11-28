import brandIconUrl from "../assets/brand-icon.png";

export function BrandMark({ size = 32 }: { size?: number }) {
  return (
    <span className="brand-mark" style={{ width: size, height: size }} aria-hidden="true">
      <img
        src={brandIconUrl}
        alt=""
        width={size}
        height={size}
        decoding="async"
        draggable={false}
      />
    </span>
  );
}
