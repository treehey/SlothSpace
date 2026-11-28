import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { BasketIcon, CheckIcon, CloseIcon, ShieldIcon } from "./Icons";
import { calculateBasketBytes, useAppStore } from "../store/appStore";
import { formatBytes } from "../lib/format";
import { useI18n } from "../lib/i18n";

export function CleanupBasket() {
  const reduced = useReducedMotion();
  const { basket, basketOpen, setBasketOpen, removeFromBasket, clearBasket, locale } =
    useAppStore();
  const t = useI18n(locale);
  const total = calculateBasketBytes(basket);
  const preserved = [...new Set(basket.flatMap((item) => item.preserved))];
  return (
    <AnimatePresence>
      {basketOpen && (
        <>
          <motion.button
            className="drawer-backdrop"
            aria-label={t.close}
            type="button"
            onClick={() => setBasketOpen(false)}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: reduced ? 0 : 0.16 }}
          />
          <motion.aside
            className="basket-drawer"
            data-testid="cleanup-basket"
            initial={{ x: "100%" }}
            animate={{ x: 0 }}
            exit={{ x: "100%" }}
            transition={{ duration: reduced ? 0 : 0.24, ease: [0.16, 1, 0.3, 1] }}
          >
            <header className="basket-header">
              <div>
                <h2>{locale === "zh" ? "先预演，再决定" : "Preview First, Then Decide"}</h2>
                <p className="dialog-context">Cleanup Basket</p>
              </div>
              <button
                className="icon-button"
                type="button"
                onClick={() => setBasketOpen(false)}
                aria-label={t.close}
              >
                <CloseIcon />
              </button>
            </header>
            <div className="basket-summary">
              <span>{t.reclaimedSpace}</span>
              <strong>{formatBytes(total)}</strong>
              <p>
                {locale === "zh"
                  ? "这是逻辑大小估算，执行前会重新计算。"
                  : "Logical estimate; will be re-verified before execution."}
              </p>
            </div>
            <div className="basket-scroll">
              {basket.length ? (
                basket.map((item, index) => (
                  <article className="basket-item" key={item.id}>
                    <div className="basket-index">{String(index + 1).padStart(2, "0")}</div>
                    <div className="basket-item-copy">
                      <div>
                        <span>{t.actionLabels[item.action] ?? item.action}</span>
                        <strong>{formatBytes(item.bytes)}</strong>
                      </div>
                      <h3>{item.name}</h3>
                      <p>{item.path}</p>
                      <div className="basket-tags">
                        <span className={`risk risk-${item.risk}`}>
                          {item.risk === "high"
                            ? t.riskHigh
                            : item.risk === "medium"
                              ? t.riskMedium
                              : t.riskLow}
                        </span>
                        <span>
                          {item.recoverable
                            ? locale === "zh"
                              ? "可恢复"
                              : "Recoverable"
                            : locale === "zh"
                              ? "由卸载器处理"
                              : "Handled by Uninstaller"}
                        </span>
                        {item.requiresAppClosed && (
                          <span>{locale === "zh" ? "需关闭应用" : "Requires App Closed"}</span>
                        )}
                      </div>
                    </div>
                    <button
                      className="plain-icon basket-remove"
                      type="button"
                      onClick={() => removeFromBasket(item.id)}
                      aria-label={`Remove ${item.name}`}
                    >
                      <CloseIcon size={15} />
                    </button>
                  </article>
                ))
              ) : (
                <div className="basket-empty">
                  <BasketIcon size={26} />
                  <h3>{t.emptyBasket}</h3>
                  <p>
                    {locale === "zh"
                      ? "从 Space Map 选择内容，查看解释后再加入。"
                      : "Select items from Space Map and inspect details first."}
                  </p>
                </div>
              )}
              {!!preserved.length && (
                <section className="preserved">
                  <h3>
                    <ShieldIcon size={15} /> {locale === "zh" ? "默认保留" : "Preserved by Default"}
                  </h3>
                  {preserved.map((item) => (
                    <div key={item}>
                      <CheckIcon size={14} />
                      <span>{item}</span>
                    </div>
                  ))}
                </section>
              )}
            </div>
            <footer className="basket-footer">
              <div className="safe-note">
                <ShieldIcon size={15} />
                <span>
                  {locale === "zh"
                    ? "不会永久删除；卸载失败后不会继续处理安装目录。"
                    : "Never permanently deletes; halts on uninstallation failure."}
                </span>
              </div>
              <div>
                <button
                  className="secondary-button"
                  type="button"
                  onClick={clearBasket}
                  disabled={!basket.length}
                >
                  {locale === "zh" ? "清空" : "Empty"}
                </button>
                <button
                  className="primary-button"
                  type="button"
                  disabled={!basket.length}
                  onClick={() => undefined}
                >
                  {locale === "zh" ? "查看执行前确认" : "Review Pre-execution"}
                </button>
              </div>
              <small>
                {locale === "zh"
                  ? "原型只生成预演，不会执行文件操作。"
                  : "Preview only; no file operations performed."}
              </small>
            </footer>
          </motion.aside>
        </>
      )}
    </AnimatePresence>
  );
}
