import { describe, expect, it } from "vitest";
import { translations, useI18n } from "./i18n";
import { useAppStore } from "../store/appStore";

describe("i18n translations", () => {
  it("contains identical keys in zh and en translations", () => {
    const zhKeys = Object.keys(translations.zh).sort();
    const enKeys = Object.keys(translations.en).sort();
    expect(zhKeys).toEqual(enKeys);
  });

  it("provides meaningful translations for critical UI terms", () => {
    const zh = useI18n("zh");
    const en = useI18n("en");

    expect(zh.brandName).toBe("SlothSpace");
    expect(en.brandName).toBe("SlothSpace");

    expect(zh.storageAnalysis).toBe("存储空间分析");
    expect(en.storageAnalysis).toBe("Storage Space Analysis");

    expect(zh.selectFolder).toBe("选择文件夹");
    expect(en.selectFolder).toBe("Select Folder");

    expect(zh.spaceMap).toBe("空间地图");
    expect(en.spaceMap).toBe("Space Map");

    expect(zh.itemsCount(2_057_056)).toBe("2,057,056 个");
    expect(en.itemsCount(2_057_056)).toBe("2,057,056 items");
    expect(zh.elapsedMs(49_159)).toBe("49,159 ms");
    expect(en.statusElapsed(49_159)).toBe("Elapsed 49,159 ms");
  });

  it("can toggle and set locale in appStore", () => {
    useAppStore.setState({ locale: "zh" });
    expect(useAppStore.getState().locale).toBe("zh");

    useAppStore.getState().toggleLocale();
    expect(useAppStore.getState().locale).toBe("en");

    useAppStore.getState().setLocale("zh");
    expect(useAppStore.getState().locale).toBe("zh");
  });
});
