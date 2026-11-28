import { Component, type ErrorInfo, type ReactNode } from "react";

interface ErrorBoundaryProps {
  /** 子组件渲染出错时显示的备用 UI，默认为内置的错误占位面板 */
  fallback?: ReactNode;
  children: ReactNode;
}

interface ErrorBoundaryState {
  error: Error | null;
}

/**
 * React 错误边界：捕获子组件树中的同步渲染错误，防止整个应用崩溃为白屏。
 *
 * 使用示例：
 * `	sx
 * <ErrorBoundary>
 *   <RiskyComponent />
 * </ErrorBoundary>
 * `
 */
export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  constructor(props: ErrorBoundaryProps) {
    super(props);
    this.state = { error: null };
  }

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    // 在生产中可接入错误上报服务；当前仅控制台记录
    console.error("[SlothSpace] 渲染错误：", error, info.componentStack);
  }

  render(): ReactNode {
    if (this.state.error) {
      if (this.props.fallback !== undefined) return this.props.fallback;
      return (
        <div
          role="alert"
          style={{
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "center",
            height: "100%",
            padding: "2rem",
            gap: "0.75rem",
            textAlign: "center",
            color: "var(--color-text-secondary, #aaa)",
          }}
        >
          <strong style={{ fontSize: "1.1rem", color: "var(--color-text, #eee)" }}>
            此区域遇到了意外错误
          </strong>
          <p style={{ margin: 0, fontSize: "0.85rem", maxWidth: "400px" }}>
            {this.state.error.message}
          </p>
          <button
            type="button"
            onClick={() => this.setState({ error: null })}
            style={{ marginTop: "0.5rem", cursor: "pointer" }}
          >
            重试
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}
