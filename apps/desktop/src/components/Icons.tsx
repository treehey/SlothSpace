import type { SVGProps } from "react";

type IconProps = SVGProps<SVGSVGElement> & { size?: number };
const icon = (children: React.ReactNode) =>
  function Icon({ size = 18, ...props }: IconProps) {
    return (
      <svg
        viewBox="0 0 24 24"
        width={size}
        height={size}
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
        {...props}
      >
        {children}
      </svg>
    );
  };

export const MapIcon = icon(
  <>
    <rect x="3" y="3" width="8" height="11" rx="1.5" />
    <rect x="13" y="3" width="8" height="6" rx="1.5" />
    <rect x="13" y="11" width="8" height="10" rx="1.5" />
    <rect x="3" y="16" width="8" height="5" rx="1.5" />
  </>,
);
export const AppsIcon = icon(
  <>
    <rect x="3" y="3" width="7" height="7" rx="2" />
    <rect x="14" y="3" width="7" height="7" rx="2" />
    <rect x="3" y="14" width="7" height="7" rx="2" />
    <rect x="14" y="14" width="7" height="7" rx="2" />
  </>,
);
export const TimelineIcon = icon(
  <>
    <path d="M4 19V5" />
    <path d="M4 12h4l3-5 4 10 2-5h3" />
  </>,
);
export const SearchIcon = icon(
  <>
    <circle cx="11" cy="11" r="6.5" />
    <path d="m16 16 4 4" />
  </>,
);
export const BasketIcon = icon(
  <>
    <path d="M4 8h16l-1 12H5L4 8Z" />
    <path d="m8 8 4-5 4 5" />
    <path d="M9 12v4M15 12v4" />
  </>,
);
export const ChevronIcon = icon(<path d="m9 6 6 6-6 6" />);
export const ArrowLeftIcon = icon(
  <>
    <path d="m15 18-6-6 6-6" />
  </>,
);
export const FolderIcon = icon(<path d="M3 7.5h7l2-2h9v14H3v-12Z" />);
export const FileIcon = icon(
  <>
    <path d="M6 3h8l4 4v14H6V3Z" />
    <path d="M14 3v5h4" />
  </>,
);
export const MoonIcon = icon(<path d="M20 15.2A8 8 0 0 1 8.8 4 8 8 0 1 0 20 15.2Z" />);
export const SunIcon = icon(
  <>
    <circle cx="12" cy="12" r="3.5" />
    <path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
  </>,
);
export const MoreIcon = icon(
  <>
    <circle cx="5" cy="12" r="1" fill="currentColor" stroke="none" />
    <circle cx="12" cy="12" r="1" fill="currentColor" stroke="none" />
    <circle cx="19" cy="12" r="1" fill="currentColor" stroke="none" />
  </>,
);
export const CloseIcon = icon(
  <>
    <path d="m6 6 12 12M18 6 6 18" />
  </>,
);
export const ShieldIcon = icon(
  <>
    <path d="M12 3 5 6v5c0 4.7 2.8 8 7 10 4.2-2 7-5.3 7-10V6l-7-3Z" />
    <path d="m9 12 2 2 4-5" />
  </>,
);
export const ExternalIcon = icon(
  <>
    <path d="M14 4h6v6M20 4l-9 9" />
    <path d="M18 13v7H4V6h7" />
  </>,
);
export const PlayIcon = icon(<path d="m8 5 11 7-11 7V5Z" />);
export const PauseIcon = icon(
  <>
    <path d="M9 5v14M15 5v14" />
  </>,
);
export const CheckIcon = icon(<path d="m5 12 4 4L19 6" />);
export const SparkIcon = icon(
  <>
    <path d="m12 3 1.2 4.8L18 9l-4.8 1.2L12 15l-1.2-4.8L6 9l4.8-1.2L12 3Z" />
    <path d="m18.5 15 .6 2.4 2.4.6-2.4.6-.6 2.4-.6-2.4-2.4-.6 2.4-.6.6-2.4Z" />
  </>,
);
export const CopyIcon = icon(
  <>
    <rect x="9" y="9" width="11" height="11" rx="2" />
    <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
  </>,
);
export const HardDriveIcon = icon(
  <>
    <path d="M22 12H2" />
    <path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11Z" />
    <circle cx="6" cy="16" r="1" fill="currentColor" stroke="none" />
    <circle cx="10" cy="16" r="1" fill="currentColor" stroke="none" />
  </>,
);
export const SidebarIcon = icon(
  <>
    <rect x="3" y="4" width="18" height="16" rx="2.5" />
    <path d="M9 4v16" />
  </>,
);
export const RefreshIcon = icon(
  <>
    <path d="M20 11a8 8 0 0 0-14.5-3.2L3 10.5" />
    <path d="M3 5v5.5h5.5" />
    <path d="M4 13a8 8 0 0 0 14.5 3.2L21 13.5" />
    <path d="M21 19v-5.5h-5.5" />
  </>,
);
export const KeyboardIcon = icon(
  <>
    <rect x="2.5" y="5" width="19" height="14" rx="2.5" />
    <path d="M6.5 9.5h.01M10 9.5h.01M13.5 9.5h.01M17 9.5h.01M6.5 13h.01M17 13h.01M9 15h6" />
  </>,
);
export const XIcon = icon(
  <>
    <path d="M18 6 6 18M6 6l12 12" />
  </>,
);
