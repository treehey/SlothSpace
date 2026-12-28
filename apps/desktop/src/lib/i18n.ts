export type Locale = "zh" | "en";

export interface TranslationSchema {
  brandName: string;
  brandBadge: string;
  readOnlyAnalysis: string;
  storageAnalysis: string;
  storageAnalysisDesc: string;
  analyzeFolder: string;
  analyzeFolderDesc: string;
  selectFolder: string;
  exploreSampleSpace: string;
  exploreSampleSpaceDesc: string;
  openSampleMap: string;
  localDrives: string;
  drivesCount: (count: number) => string;
  scanDrive: string;
  clickToAnalyze: string;
  usedPercent: (percent: number) => string;
  freeBadge: (free: string) => string;
  spaceMap: string;
  appMap: string;
  timeline: string;
  searchPlaceholderReal: string;
  searchPlaceholderSynthetic: string;
  toggleThemeLight: string;
  toggleThemeDark: string;
  toggleLocale: string;
  backToStart: string;
  goUp: string;
  historyBack: string;
  historyForward: string;
  colorByType: string;
  colorByAge: string;
  colorByOwner: string;
  metricLogical: string;
  metricAllocated: string;
  filterAllTypes: string;
  filterDirectories: string;
  filterFiles: string;
  filterLinks: string;
  filterAllAge: string;
  filterWeek: string;
  filterQuarter: string;
  filterYear: string;
  filterUnknownAge: string;
  sortSize: string;
  sortName: string;
  sortModified: string;
  reduceMotion: string;
  logicalSize: string;
  allocatedSize: string;
  filesCount: string;
  lastModified: string;
  contentType: string;
  risk: string;
  scanStatus: string;
  hardLinks: string;
  reparseTag: string;
  ownershipJudgement: string;
  inBasket: string;
  addToBasket: string;
  revealInExplorer: string;
  cannotDetermine: string;
  clickToInspect: string;
  itemsCount: (count: number) => string;
  directory: string;
  file: string;
  reparsePoint: string;
  riskBlocked: string;
  riskHigh: string;
  riskMedium: string;
  riskLow: string;
  basketTitle: string;
  close: string;
  reclaimedSpace: string;
  confirmRecycle: string;
  emptyBasket: string;
  cancel: string;
  cancelScan: string;
  cancelling: string;
  continueInBackground: string;
  readingMetadata: string;
  observedItems: (items: string, issues: string) => string;
  syntheticScanningTitle: string;
  syntheticScanningDesc: string;
  livePreviewBadge: string;
  realScanBadge: string;
  sampleBadge: string;
  timeChangeHeader: string;
  timeChangeDesc: string;
  readOnlyMetadataBadge: string;
  elapsedMs: (ms: number | null) => string;
  partialScanDisclaimer: string;
  livePreviewDisclaimer: (seen: number, omitted: number) => string;
  viewIssueSamples: string;
  scanRootPlaceholder: string;
  windowsPickerNote: string;
  invalidUtf16Note: string;
  browserPreviewNote: string;
  serviceUnavailable: string;
  searchPendingNote: string;
  searchNoMatches: string;
  searchTruncatedNote: string;
  showMoreItems: (count: number, remaining: number) => string;
  spaceGuardActive: string;
  spaceGuardDesc: string;
  fullScanHierarchy: string;
  fullScanHierarchyDesc: string;
  previewHierarchy: string;
  previewHierarchyDesc: string;
  scanResultBannerAria: string;
  loadingVolumes: string;
  connectingChannel: string;
  channelFailed: string;
  scanFailedTitle: string;
  scanCancelledNote: string;
  detailsTitle: string;
  sidebarTitle: string;
  searchingShort: string;
  searchResultsCount: (count: number) => string;
  toggleSidebarCollapse: string;
  toggleSidebarExpand: string;
  copyPath: string;
  copiedPath: string;
  scopeShareLabel: string;
  unknownCapacity: string;
  mainNavAria: string;
  colorModeAria: string;
  sizeMetricAria: string;
  typeFilterAria: string;
  ageFilterAria: string;
  sortFilterAria: string;
  datasetFilterAria: string;
  allocatedPreviewDisabledTitle: string;
  allocatedIncompleteTitle: string;
  clearSearch: string;
  resetFilters: string;
  mapEmptyFiltered: string;
  legendObserved: string;
  legendIncomplete: string;
  legendRealPreviewNote: string;
  legendRealCompleteNote: string;
  legendApp: string;
  legendCache: string;
  legendUser: string;
  legendSystem: string;
  legendSyntheticNote: string;
  statusSampleReady: string;
  statusSelectedCount: (count: number) => string;
  statusSyntheticCounts: (files: string, dirs: string) => string;
  statusWaitingFirstResult: string;
  statusElapsed: (ms: number) => string;
  statusLayoutPending: string;
  statusReadOnlyMode: string;
  statusSampleMode: string;
  statusCancellingShort: string;
  lingeringWorkersWarning: (count: string) => string;
  syntheticModalAria: string;
  syntheticNodeCount: (count: string) => string;
  treemapAriaLabel: (
    focusName: string,
    visibleCount: number,
    selectedName: string,
    canDrill: boolean,
  ) => string;
  guideDrillHint: string;
  guideSelectHint: string;
  guideFilesCount: (count: string) => string;
  tileItemsCount: (count: string) => string;
  openAccessibleList: (count: number) => string;
  closeAccessibleList: string;
  accessibleListAria: (focusName: string) => string;
  accessibleListTitle: string;
  accessibleListPage: (page: number, total: number) => string;
  prevPage: string;
  nextPage: string;
  tooltipMetaDir: string;
  tooltipMetaLink: string;
  tooltipMetaFile: string;
  tooltipLastModified: (dateText: string) => string;
  tooltipDrillHint: string;
  readOnlyFooterNote: string;
  readOnlyCardTitle: string;
  pathEscapedNote: string;
  shortcutsButtonLabel: string;
  shortcutsTitle: string;
  shortcutsSubtitle: string;
  shortcutsClose: string;
  shortcutItems: Array<{ keys: string[]; label: string }>;
  scanStatuses: Record<string, string>;
  scanIssues: Record<string, string>;
  categories: Record<string, { label: string; desc: string }>;
  sourceStates: Record<string, string>;
  readOnlyExplanations: Record<string, string>;
  actionLabels: Record<string, string>;
  executionStatuses: Record<string, string>;
  cleanup: {
    basketButton: string;
    scanNotReady: string;
    safetyPreviewPill: string;
    serverPreviewTitle: string;
    serverPreviewDesc: string;
    inPreviewButton: string;
    blockedButton: string;
    addToPreviewButton: string;
    blockRootReason: string;
    blockLinkReason: string;
    blockIncompleteReason: string;
    blockUnsupportedReason: string;
    readyToPreviewHint: string;
    drawerAriaLabel: string;
    closeBackdropAria: string;
    contextBadge: string;
    headingResult: string;
    headingLocked: string;
    headingDraft: string;
    summaryPreviewLabel: string;
    summarySelectedLabel: string;
    summaryExecutableCount: (count: number) => string;
    summarySelectedCount: (count: number) => string;
    summaryEstimatedMove: (bytes: string) => string;
    summaryRustAuthorityNote: string;
    pendingPreviewTag: string;
    sizePendingCheck: string;
    removeItemAria: (name: string) => string;
    toolsAria: string;
    filterLabel: string;
    filterAria: string;
    filterAll: (count: number) => string;
    filterReady: string;
    filterBlocked: string;
    filterHigh: string;
    sortLabel: string;
    sortAria: string;
    sortRisk: string;
    sortSize: string;
    sortPath: string;
    showingCount: (shown: number, total: number) => string;
    itemStatusBlocked: string;
    itemStatusRecycle: string;
    userDataAckLabel: string;
    expand: string;
    collapse: string;
    copyPath: string;
    openLocation: string;
    openingLocation: string;
    detailCategory: string;
    detailRisk: string;
    detailAllocatedEstimate: string;
    selectItemTitle: string;
    selectItemSrOnly: string;
    filterEmptyTitle: string;
    filterEmptyDesc: string;
    safePreviewReady: string;
    resultCompletedTitle: string;
    resultCancelledTitle: string;
    resultFailedTitle: string;
    resultUnknownTitle: string;
    resultPartialTitle: string;
    resultCountsSummary: (
      succeeded: number,
      skipped: number,
      failed: number,
      cancelled: number,
      unknown: number,
    ) => string;
    resultEstimateNote: (bytes: string) => string;
    rescanStatusLabel: string;
    rescanComplete: string;
    rescanIncomplete: string;
    rescanLogicalDeltaLabel: string;
    rescanAllocatedDeltaLabel: string;
    rescanVolumeDeltaLabel: string;
    rescanVolumeDeltaHint: string;
    auditDegradedWarning: string;
    rescanNoteMeasured: string;
    rescanNoteUnverified: string;
    resultListAria: string;
    emptyTitle: string;
    emptyDesc: string;
    footerSafeNote: string;
    clearButton: string;
    checkingPreview: string;
    checkPreviewButton: string;
    confirmCheckboxLabel: string;
    confirmingButton: string;
    lockPlanButton: string;
    lockedNote: string;
    stopRemainingButton: string;
    movingToRecycle: string;
    movingProgress: (done: number, total: number) => string;
    moveToRecycleButton: string;
    retryBlockedNote: string;
    retrySafeTitle: string;
    retryUnsafeTitle: string;
    rebuildingDraft: string;
    retryUnfinishedButton: (count: number) => string;
    rescanNowButton: string;
    returnToSpaceMap: string;
    cancelRequestedMessage: string;
    copiedDisplayPathMessage: string;
    clipboardUnavailable: string;
    fallbackError: string;
    retryCreatedMessage: (count: number) => string;
    partialGuidanceNote: string;
    draftInboxTitle: string;
    draftInboxBadge: string;
    draftInboxHint: string;
    draftImportButton: string;
    draftImportingButton: string;
    draftDismissButton: string;
    draftOriginBanner: (agent: string, title: string) => string;
    draftSkippedSummary: (count: number) => string;
    draftReasonPrefix: string;
  };
}

export const translations: Record<Locale, TranslationSchema> = {
  zh: {
    brandName: "SlothSpace",
    brandBadge: "本地优先",
    readOnlyAnalysis: "只读元数据分析",
    storageAnalysis: "存储空间分析",
    storageAnalysisDesc:
      "选择本地驱动器或指定文件夹，可视化查看存储占用与文件分布。扫描只读取文件系统元数据，不修改文件。",
    analyzeFolder: "分析指定文件夹",
    analyzeFolderDesc: "选择任意项目、应用缓存或下载目录进行深入分析",
    selectFolder: "选择文件夹",
    exploreSampleSpace: "体验演示空间",
    exploreSampleSpaceDesc: "使用确定性测试数据探索空间地图与时间线功能",
    openSampleMap: "打开示例 Space Map",
    localDrives: "本地驱动器",
    drivesCount: (count: number) => `${count} 个卷`,
    scanDrive: "扫描",
    clickToAnalyze: "点击开始分析",
    usedPercent: (percent: number) => `${percent}% 已使用`,
    freeBadge: (free: string) => `剩余 ${free}`,
    spaceMap: "空间地图",
    appMap: "应用分布",
    timeline: "时间线",
    searchPlaceholderReal: "搜索扫描范围内的文件或目录",
    searchPlaceholderSynthetic: "搜索文件、目录或应用",
    toggleThemeLight: "切换浅色主题",
    toggleThemeDark: "切换深色主题",
    toggleLocale: "English",
    backToStart: "返回启动页",
    goUp: "返回上级",
    historyBack: "后退导航历史",
    historyForward: "前进导航历史",
    colorByType: "类型",
    colorByAge: "时间",
    colorByOwner: "应用归属",
    metricLogical: "逻辑大小",
    metricAllocated: "实际占用",
    filterAllTypes: "全部类型",
    filterDirectories: "目录",
    filterFiles: "文件",
    filterLinks: "链接",
    filterAllAge: "全部时间",
    filterWeek: "最近 7 天",
    filterQuarter: "最近 90 天",
    filterYear: "一年前",
    filterUnknownAge: "时间未知",
    sortSize: "按大小",
    sortName: "按名称",
    sortModified: "按最近写入",
    reduceMotion: "减少动画",
    logicalSize: "逻辑大小",
    allocatedSize: "实际占用",
    filesCount: "文件",
    lastModified: "最近写入",
    contentType: "内容类型",
    risk: "风险",
    scanStatus: "扫描状态",
    hardLinks: "硬链接计数",
    reparseTag: "重解析标签",
    ownershipJudgement: "归属判断",
    inBasket: "已在清理篮子",
    addToBasket: "加入清理篮子",
    revealInExplorer: "在文件资源管理器中查看",
    cannotDetermine: "无法确定",
    clickToInspect: "单击项目查看详情",
    itemsCount: (count: number) => `${count.toLocaleString("zh-CN")} 个`,
    directory: "目录",
    file: "文件",
    reparsePoint: "重解析点",
    riskBlocked: "已保护",
    riskHigh: "高",
    riskMedium: "中",
    riskLow: "低",
    basketTitle: "Cleanup Basket 安全预演",
    close: "关闭",
    reclaimedSpace: "预计释放空间",
    confirmRecycle: "移入 Windows 回收站",
    emptyBasket: "清理篮子为空",
    cancel: "取消",
    cancelScan: "取消扫描",
    cancelling: "正在安全取消…",
    continueInBackground: "在后台继续分析",
    readingMetadata: "正在读取文件系统元数据…",
    observedItems: (items: string, issues: string) => `已观察 ${items} 个项目 · ${issues} 个问题`,
    syntheticScanningTitle: "正在整理示例空间结构",
    syntheticScanningDesc: "正在生成虚拟层级树，SlothSpace 没有读取真实磁盘。",
    livePreviewBadge: "扫描发现预览",
    realScanBadge: "真实只读扫描",
    sampleBadge: "示例空间",
    timeChangeHeader: "空间变化回放",
    timeChangeDesc: "对比前后快照，直观掌握存储占用增长与收缩。",
    readOnlyMetadataBadge: "只读元数据",
    elapsedMs: (ms: number | null) =>
      ms === null ? "耗时待确认" : `${ms.toLocaleString("zh-CN")} ms`,
    partialScanDisclaimer:
      "当前视图不是完整磁盘结果；未读取或取消后的范围不得用于判断全部空间占用。",
    livePreviewDisclaimer: (seen: number, omitted: number) =>
      `正在显示 ${seen.toLocaleString("zh-CN")} 个已发现项目的有界预览；${
        omitted > 0 ? `另有 ${omitted.toLocaleString("zh-CN")} 个已发现项目等待完整层级；` : ""
      }目录层级将在汇总完成并通过校验后替换，当前预览不代表完整空间分布。`,
    viewIssueSamples: "查看问题样例（最多 3 项）",
    scanRootPlaceholder: "（扫描根）",
    windowsPickerNote: "关闭 Windows 选择窗口即可返回，不会开始扫描。",
    invalidUtf16Note: "路径包含无效 UTF-16 单元，界面已用明确的转义文本显示。",
    browserPreviewNote: "浏览器预览不会读取本机卷；请从 Tauri 桌面应用启动真实扫描。",
    serviceUnavailable: "Windows 扫描服务暂时不可用。",
    searchPendingNote: "正在本地搜索扫描范围…",
    searchNoMatches: "没有匹配项。换一个文件或目录名称试试。",
    searchTruncatedNote: "结果过多，仅显示相关度最高的 200 项。请继续缩小关键词。",
    showMoreItems: (count: number, remaining: number) =>
      `再显示 ${count} 项 · 仍有 ${remaining.toLocaleString("zh-CN")} 项`,
    spaceGuardActive: "Space Guard 已开启",
    spaceGuardDesc: "系统与共享目录受保护，不可加入清理篮子",
    fullScanHierarchy: "完整扫描层级",
    fullScanHierarchyDesc: "按节点身份展开真实目录；小项目也可从辅助列表访问",
    previewHierarchy: "扫描中预览",
    previewHierarchyDesc: "仅显示已发现文件；目录层级会在扫描汇总后出现",
    scanResultBannerAria: "真实扫描结果状态",
    loadingVolumes: "正在读取本地卷信息…",
    connectingChannel: "正在建立只读扫描事件通道；准备完成后即可选择范围。",
    channelFailed: "无法连接扫描事件通道，请重新启动 SlothSpace。",
    scanFailedTitle: "扫描未能开始。",
    scanCancelledNote: "扫描已取消；未将部分数据当作完整结果。",
    detailsTitle: "详情",
    sidebarTitle: "目录",
    searchingShort: "正在搜索",
    searchResultsCount: (count: number) => `${count.toLocaleString("zh-CN")} 结果`,
    toggleSidebarCollapse: "收起目录栏",
    toggleSidebarExpand: "展开目录栏",
    copyPath: "复制路径",
    copiedPath: "已复制",
    scopeShareLabel: "占当前范围",
    unknownCapacity: "容量未知",
    mainNavAria: "主视图",
    colorModeAria: "空间地图着色方式",
    sizeMetricAria: "面积大小指标",
    typeFilterAria: "内容类型筛选",
    ageFilterAria: "修改时间筛选",
    sortFilterAria: "列表排序",
    datasetFilterAria: "合成数据规模",
    allocatedPreviewDisabledTitle: "扫描仍在进行中，当前仅显示已发现项目的预览",
    allocatedIncompleteTitle: "当前范围的实际占用不完整",
    clearSearch: "清除搜索",
    resetFilters: "重置筛选",
    mapEmptyFiltered: "当前筛选没有可显示项目。清除类型或时间筛选即可恢复。",
    legendObserved: "元数据已读取",
    legendIncomplete: "读取不完整或未跟随",
    legendRealPreviewNote: "面积只表示已发现项目；灰度不表示风险或归属",
    legendRealCompleteNote: "面积表示逻辑大小；灰度不表示风险或归属",
    legendApp: "应用",
    legendCache: "缓存",
    legendUser: "用户数据",
    legendSystem: "系统保护",
    legendSyntheticNote: "相同物理文件的实际占用只会计算一次",
    statusSampleReady: "合成快照已就绪",
    statusSelectedCount: (count: number) => `已选择 ${count.toLocaleString("zh-CN")} 项`,
    statusSyntheticCounts: (files: string, dirs: string) => `${files} 个文件 · ${dirs} 个目录`,
    statusWaitingFirstResult: "正在等待首批结果",
    statusElapsed: (ms: number) => `耗时 ${ms.toLocaleString("zh-CN")} ms`,
    statusLayoutPending: "布局耗时待基准",
    statusReadOnlyMode: "扫描只读",
    statusSampleMode: "本地演示",
    statusCancellingShort: "正在取消…",
    lingeringWorkersWarning: (count: string) =>
      `有 ${count} 个系统读取未在取消窗口内返回。为避免累积后台读取，请重新启动 SlothSpace 后再扫描。`,
    syntheticModalAria: "模拟扫描",
    syntheticNodeCount: (count: string) => `${count} 个虚拟节点`,
    treemapAriaLabel: (
      focusName: string,
      visibleCount: number,
      selectedName: string,
      canDrill: boolean,
    ) =>
      `${focusName} 的空间地图，${visibleCount} 个可见区域。当前选择 ${selectedName}。使用方向键移动${canDrill ? "，Enter 钻取" : ""}，Backspace 返回。`,
    guideDrillHint: "双击目录钻取",
    guideSelectHint: "单击项目查看详情",
    guideFilesCount: (count: string) => `${count} 个文件`,
    tileItemsCount: (count: string) => `${count} 项`,
    openAccessibleList: (count: number) => `辅助列表 · ${count.toLocaleString("zh-CN")} 项`,
    closeAccessibleList: "关闭辅助列表",
    accessibleListAria: (focusName: string) => `${focusName} 的等价文件列表`,
    accessibleListTitle: "当前范围辅助列表",
    accessibleListPage: (page: number, total: number) => `第 ${page} / ${total} 页`,
    prevPage: "上一页",
    nextPage: "下一页",
    tooltipMetaDir: "只读元数据 · 目录",
    tooltipMetaLink: "只读元数据 · 重解析点",
    tooltipMetaFile: "只读元数据 · 文件",
    tooltipLastModified: (dateText: string) => `最近写入 ${dateText}`,
    tooltipDrillHint: "双击进入目录",
    readOnlyFooterNote: "分析结果仅用于浏览和定位，不会移动、删除或卸载文件。",
    readOnlyCardTitle: "只读探索说明",
    pathEscapedNote: "路径含无效 UTF-16 单元，以上为明确转义显示。",
    shortcutsButtonLabel: "快捷键",
    shortcutsTitle: "键盘快捷键",
    shortcutsSubtitle: "全键盘流畅浏览空间地图与目录树",
    shortcutsClose: "关闭",
    shortcutItems: [
      { keys: ["Ctrl", "K"], label: "聚焦搜索范围" },
      { keys: ["Ctrl", "L"], label: "复制当前选中路径" },
      { keys: ["["], label: "收起或展开目录栏" },
      { keys: ["↑ ↓ ← →"], label: "在空间地图块间移动选择" },
      { keys: ["Enter"], label: "钻入当前选中目录" },
      { keys: ["Backspace"], label: "返回上级目录" },
      { keys: ["Alt", "← / →"], label: "后退 / 前进浏览历史" },
      { keys: ["?"], label: "打开或关闭快捷键说明" },
    ],
    scanStatuses: {
      picking: "等待选择目录",
      starting: "正在建立扫描任务",
      preparing: "正在检查扫描范围",
      enumerating: "正在读取目录元数据",
      aggregating: "正在汇总结果",
      "cancel-requested": "正在安全取消",
      completed: "扫描完成",
      partial: "部分扫描完成",
      cancelled: "扫描已取消",
      failed: "扫描失败",
      idle: "等待扫描",
    },
    scanIssues: {
      "access-denied": "无权限",
      "not-found": "扫描期间已消失",
      "changed-during-scan": "扫描期间发生变化",
      "reparse-point-not-followed": "重解析点未跟随",
      "metadata-unavailable": "元数据不可用",
      "invalid-root": "扫描范围无效",
      "unsupported-root": "不支持的扫描范围",
      "platform-error": "Windows 平台错误",
    },
    categories: {
      application: {
        label: "已安装应用",
        desc: "应通过可信系统信息提供的官方卸载入口处理。用户配置与项目数据会单独保留。",
      },
      cache: {
        label: "可重新生成缓存",
        desc: "关联应用可以重新生成这些内容。清理后第一次启动或打开项目可能较慢。",
      },
      "user-data": {
        label: "用户数据",
        desc: "这看起来包含用户创建的内容或配置。SlothSpace 默认建议保留。",
      },
      system: {
        label: "系统或共享组件",
        desc: "这是受保护的系统或共享组件，SlothSpace 不提供直接删除。",
      },
      ordinary: {
        label: "普通文件",
        desc: "可以先加入清理篮子预演；执行时默认移入 Windows 回收站。",
      },
      unknown: {
        label: "无法判断",
        desc: "归属证据不足。请先查看位置，SlothSpace 不会自动将它标记为垃圾。",
      },
    },
    sourceStates: {
      complete: "观察完整",
      "access-denied": "访问被拒绝",
      "link-not-followed": "链接目标未跟随",
      disappeared: "扫描期间已消失",
      "changed-during-scan": "扫描期间发生变化",
      "descendant-incomplete": "部分后代未完整读取",
      "metadata-unavailable": "部分元数据不可用",
    },
    readOnlyExplanations: {
      "link-not-followed": "该位置是重解析点。SlothSpace 记录了它，但没有读取目标。",
      "access-denied": "Windows 拒绝了访问；此分支没有被当作零字节或完整结果。",
      "changed-during-scan": "对象在扫描期间发生变化；当前大小不能视为稳定快照。",
      disappeared: "对象在扫描期间消失；结果保留该事实而不伪造大小。",
      "metadata-unavailable": "部分元数据不可用；实际占用或子树统计可能未知。",
      "descendant-incomplete": "该目录自身可读，但至少一个后代未完整读取；汇总不能视为完整结果。",
      default: "仅浏览文件系统元数据，可在资源管理器中定位已核实的项目，不会修改文件。",
    },
    actionLabels: {
      recycle: "移入回收站",
      "clear-cache": "清理缓存",
      "official-uninstall": "官方卸载",
    },
    executionStatuses: {
      succeeded: "已移入回收站",
      skipped: "已安全跳过",
      failed: "未完成",
      cancelled: "尚未开始",
      unknown: "需要重新核对",
      pending: "等待处理",
      running: "系统处理中",
    },
    cleanup: {
      basketButton: "Cleanup Basket",
      scanNotReady: "扫描未就绪",
      safetyPreviewPill: "安全预演",
      serverPreviewTitle: "服务端安全预演",
      serverPreviewDesc:
        "加入篮子只会发送节点标识。Rust 会在预演和执行前重新核对路径、对象身份与系统保护规则。",
      inPreviewButton: "已加入本次预演",
      blockedButton: "不可加入预演",
      addToPreviewButton: "加入安全预演",
      blockRootReason: "当前扫描根不能作为清理目标。请展开并选择具体文件或子目录。",
      blockLinkReason: "重解析点不会进入回收站预演。",
      blockIncompleteReason: "此项目未被完整观察；请重新扫描或下钻完整子目录后再检查。",
      blockUnsupportedReason: "此内容类型不属于普通回收站操作范围。",
      readyToPreviewHint: "不会立即操作文件；下一步必须在 Cleanup Basket 中查看服务端预演。",
      drawerAriaLabel: "Cleanup Basket 安全预演",
      closeBackdropAria: "关闭清理篮子",
      contextBadge: "Cleanup Basket · Local only",
      headingResult: "回收结果",
      headingLocked: "准备移入回收站",
      headingDraft: "先预演，再决定",
      summaryPreviewLabel: "本次预演",
      summarySelectedLabel: "已选择",
      summaryExecutableCount: (count: number) => `${count} 项可执行`,
      summarySelectedCount: (count: number) => `${count} 项`,
      summaryEstimatedMove: (bytes: string) => `预计从当前卷移出 ${bytes}。`,
      summaryRustAuthorityNote: "大小与可执行性只由本地 Rust 安全服务在预演时决定。",
      pendingPreviewTag: "待服务端预演",
      sizePendingCheck: "大小待核对",
      removeItemAria: (name: string) => `移除 ${name}`,
      toolsAria: "篮子查看选项",
      filterLabel: "筛选",
      filterAria: "按风险和状态筛选",
      filterAll: (count: number) => `全部 · ${count}`,
      filterReady: "可执行",
      filterBlocked: "已阻断",
      filterHigh: "高风险",
      sortLabel: "排序",
      sortAria: "篮子排序",
      sortRisk: "风险优先",
      sortSize: "大小优先",
      sortPath: "路径",
      showingCount: (shown: number, total: number) => `显示 ${shown} / ${total}`,
      itemStatusBlocked: "已阻断",
      itemStatusRecycle: "将移入 Windows 回收站",
      userDataAckLabel: "我理解这可能包含用户数据，默认应保留。",
      expand: "展开",
      collapse: "收起",
      copyPath: "复制路径",
      openLocation: "打开位置",
      openingLocation: "正在打开",
      detailCategory: "分类",
      detailRisk: "风险",
      detailAllocatedEstimate: "实际占用估算",
      selectItemTitle: "仅调整本次预演，不直接操作文件",
      selectItemSrOnly: "选择此项目",
      filterEmptyTitle: "当前筛选没有项目",
      filterEmptyDesc: "调整筛选不会改变计划，也不会绕过阻断项。",
      safePreviewReady: "已完成路径、身份与 Space Guard 预演。",
      resultCompletedTitle: "已完成回收站操作",
      resultCancelledTitle: "已停止剩余操作",
      resultFailedTitle: "回收站操作未完成",
      resultUnknownTitle: "操作结果需要重新核对",
      resultPartialTitle: "操作已结束，需要核对",
      resultCountsSummary: (succeeded, skipped, failed, cancelled, unknown) =>
        `成功 ${succeeded} 项，跳过 ${skipped} 项，失败 ${failed} 项，取消 ${cancelled} 项，待核对 ${unknown} 项。`,
      resultEstimateNote: (bytes: string) =>
        `预演估计从源范围移出 ${bytes}；回收站通常仍占用同一卷空间。`,
      rescanStatusLabel: "复扫状态",
      rescanComplete: "完整",
      rescanIncomplete: "不完整",
      rescanLogicalDeltaLabel: "源范围逻辑变化",
      rescanAllocatedDeltaLabel: "源范围实际占用变化",
      rescanVolumeDeltaLabel: "卷可用空间变化",
      rescanVolumeDeltaHint: "正数表示卷可用空间增加；回收站移动通常接近 0。",
      auditDegradedWarning: "审计日志未完整写入；请重新扫描再继续。",
      rescanNoteMeasured: "以上复扫反映当前扫描范围；其他系统活动仍可能影响卷的可用空间。",
      rescanNoteUnverified: "结果仅表示 Shell 的本次反馈。请重新扫描以确认实际释放空间并刷新地图。",
      resultListAria: "逐项回收结果",
      emptyTitle: "还没有选择项目",
      emptyDesc: "从真实 Space Map 或搜索结果中选择内容；服务端会逐项决定能否预演。",
      footerSafeNote: "只会使用 Windows 回收站；不会永久删除，也不会卸载应用。",
      clearButton: "清空",
      checkingPreview: "正在预演…",
      checkPreviewButton: "检查预演",
      confirmCheckboxLabel: "我已核对每项影响，并理解它们将移入 Windows 回收站。",
      confirmingButton: "正在确认…",
      lockPlanButton: "锁定此计划",
      lockedNote: "计划已锁定；执行前仍会重新核对对象。",
      stopRemainingButton: "停止剩余项目",
      movingToRecycle: "正在移入回收站…",
      movingProgress: (done: number, total: number) => `正在移入回收站（${done} / ${total}）…`,
      moveToRecycleButton: "移入 Windows 回收站",
      retryBlockedNote: "当前结果或审计仍需核对。重新扫描后再建立新计划，避免重复处理未知项目。",
      retrySafeTitle: "只把失败、跳过和未开始项目加入全新的预演",
      retryUnsafeTitle: "存在待核对、审计或复扫问题；请先重新扫描",
      rebuildingDraft: "正在建立新计划…",
      retryUnfinishedButton: (count: number) => `为 ${count} 项重新预演`,
      rescanNowButton: "重新扫描当前范围",
      returnToSpaceMap: "返回 Space Map",
      cancelRequestedMessage: "已请求停止尚未开始的项目；正在执行的 Shell 操作会先返回结果。",
      copiedDisplayPathMessage: "已复制展示路径；复制不会授权任何文件操作。",
      clipboardUnavailable: "系统剪贴板暂时不可用。",
      fallbackError: "清理服务暂时不可用；未执行任何文件操作。",
      retryCreatedMessage: (count: number) =>
        `已为 ${count} 个未完成项目建立新计划；成功和待核对项目没有加入。`,
      partialGuidanceNote:
        "提示：若目标目录内包含符号链接或无权限子项，服务端会安全阻断整目录；可下钻选择其中完整的具体子目录或文件。",
      draftInboxTitle: "待审外部清理草案（未执行）",
      draftInboxBadge: "外部 Agent 建议",
      draftInboxHint:
        "外部建议不具备任何执行权限；导入后仍由本地 Rust 重新核验身份、风险与 Space Guard。",
      draftImportButton: "核验并导入预演",
      draftImportingButton: "正在核验导入…",
      draftDismissButton: "忽略",
      draftOriginBanner: (agent: string, title: string) =>
        `外部草案来源：${agent} · ${title}（仅供参考，请人工核实每项路径与影响）`,
      draftSkippedSummary: (count: number) =>
        `另有 ${count} 项未能与当前扫描身份匹配，已被安全跳过。`,
      draftReasonPrefix: "外部建议理由：",
    },
  },
  en: {
    brandName: "SlothSpace",
    brandBadge: "Local-First",
    readOnlyAnalysis: "Read-only Metadata Analysis",
    storageAnalysis: "Storage Space Analysis",
    storageAnalysisDesc:
      "Select a local drive or custom folder to visualize storage allocation and directory composition. Scans only read filesystem metadata without modifying files.",
    analyzeFolder: "Analyze Custom Folder",
    analyzeFolderDesc:
      "Select any development project, app cache, or download directory for analysis",
    selectFolder: "Select Folder",
    exploreSampleSpace: "Explore Sample Space",
    exploreSampleSpaceDesc:
      "Explore interactive Space Map and Timeline features using deterministic sample data",
    openSampleMap: "Open Sample Space Map",
    localDrives: "Local Drives",
    drivesCount: (count: number) => `${count} Volumes`,
    scanDrive: "Scan",
    clickToAnalyze: "Click to analyze",
    usedPercent: (percent: number) => `${percent}% used`,
    freeBadge: (free: string) => `${free} free`,
    spaceMap: "Space Map",
    appMap: "App Map",
    timeline: "Timeline",
    searchPlaceholderReal: "Search files or folders in scan range",
    searchPlaceholderSynthetic: "Search files, folders or applications",
    toggleThemeLight: "Switch to Light Theme",
    toggleThemeDark: "Switch to Dark Theme",
    toggleLocale: "中文",
    backToStart: "Back to Start",
    goUp: "Go Up",
    historyBack: "History Back",
    historyForward: "History Forward",
    colorByType: "Type",
    colorByAge: "Age",
    colorByOwner: "Ownership",
    metricLogical: "Logical Size",
    metricAllocated: "Allocated Size",
    filterAllTypes: "All Types",
    filterDirectories: "Directories",
    filterFiles: "Files",
    filterLinks: "Links",
    filterAllAge: "All Time",
    filterWeek: "Past 7 Days",
    filterQuarter: "Past 90 Days",
    filterYear: "Over 1 Year Ago",
    filterUnknownAge: "Unknown Date",
    sortSize: "By Size",
    sortName: "By Name",
    sortModified: "By Last Modified",
    reduceMotion: "Reduce Motion",
    logicalSize: "Logical Size",
    allocatedSize: "Allocated Size",
    filesCount: "Files",
    lastModified: "Last Modified",
    contentType: "Content Type",
    risk: "Risk",
    scanStatus: "Scan Status",
    hardLinks: "Hard Link Count",
    reparseTag: "Reparse Tag",
    ownershipJudgement: "Ownership",
    inBasket: "In Basket",
    addToBasket: "Add to Basket",
    revealInExplorer: "Reveal in File Explorer",
    cannotDetermine: "Indeterminate",
    clickToInspect: "Click an item to inspect details",
    itemsCount: (count: number) => `${count.toLocaleString("en-US")} items`,
    directory: "Directory",
    file: "File",
    reparsePoint: "Reparse Point",
    riskBlocked: "Protected",
    riskHigh: "High",
    riskMedium: "Medium",
    riskLow: "Low",
    basketTitle: "Cleanup Basket Preview",
    close: "Close",
    reclaimedSpace: "Reclaimable Space",
    confirmRecycle: "Move to Windows Recycle Bin",
    emptyBasket: "Cleanup Basket is empty",
    cancel: "Cancel",
    cancelScan: "Cancel Scan",
    cancelling: "Cancelling safely…",
    continueInBackground: "Continue in Background",
    readingMetadata: "Reading filesystem metadata…",
    observedItems: (items: string, issues: string) => `${items} items observed · ${issues} issues`,
    syntheticScanningTitle: "Generating Sample Space",
    syntheticScanningDesc: "Building virtual directory tree without touching actual disk.",
    livePreviewBadge: "Live Discovery Preview",
    realScanBadge: "Read-only Scan",
    sampleBadge: "Sample Space",
    timeChangeHeader: "Storage Change Timeline",
    timeChangeDesc: "Compare snapshots to clearly see growth, shrinkage, and removed items.",
    readOnlyMetadataBadge: "Read-only Metadata",
    elapsedMs: (ms: number | null) =>
      ms === null ? "Timing pending" : `${ms.toLocaleString("en-US")} ms`,
    partialScanDisclaimer:
      "Current view is a partial disk result; scope not yet read cannot be used to determine total space allocation.",
    livePreviewDisclaimer: (seen: number, omitted: number) =>
      `Showing bounded preview of ${seen.toLocaleString("en-US")} discovered items; ${
        omitted > 0
          ? `another ${omitted.toLocaleString("en-US")} discovered items awaiting hierarchy; `
          : ""
      }directory hierarchy will update once aggregation completes and passes validation.`,
    viewIssueSamples: "View sample issues (up to 3)",
    scanRootPlaceholder: "(Scan Root)",
    windowsPickerNote: "Close the Windows selection window to return without starting a scan.",
    invalidUtf16Note:
      "Path contains invalid UTF-16 code units, displayed as explicit escaped text.",
    browserPreviewNote:
      "Browser preview cannot read local volumes; please launch real scan from Tauri desktop app.",
    serviceUnavailable: "Windows scan service is temporarily unavailable.",
    searchPendingNote: "Searching scan scope locally…",
    searchNoMatches: "No matches found. Try another file or folder name.",
    searchTruncatedNote: "Too many results, showing top 200 matches. Please narrow down keywords.",
    showMoreItems: (count: number, remaining: number) =>
      `Show ${count} more · ${remaining.toLocaleString("en-US")} remaining`,
    spaceGuardActive: "Space Guard Active",
    spaceGuardDesc: "Protected system and shared directories cannot be added to basket",
    fullScanHierarchy: "Full Scan Hierarchy",
    fullScanHierarchyDesc:
      "Expand directories by node identity; small items accessible from sidebar",
    previewHierarchy: "Scanning Preview",
    previewHierarchyDesc:
      "Showing discovered files only; directory hierarchy appears upon aggregation",
    scanResultBannerAria: "Real Scan Result Status",
    loadingVolumes: "Reading local drive volumes…",
    connectingChannel: "Establishing read-only scan event channel; ready shortly.",
    channelFailed: "Failed to connect to scan channel. Please restart SlothSpace.",
    scanFailedTitle: "Scan failed to start.",
    scanCancelledNote: "Scan cancelled; partial results will not be treated as complete.",
    detailsTitle: "Details",
    sidebarTitle: "Directories",
    searchingShort: "Searching",
    searchResultsCount: (count: number) => `${count.toLocaleString("en-US")} matches`,
    toggleSidebarCollapse: "Collapse Sidebar",
    toggleSidebarExpand: "Expand Sidebar",
    copyPath: "Copy path",
    copiedPath: "Copied",
    scopeShareLabel: "Share of scope",
    unknownCapacity: "Capacity unknown",
    mainNavAria: "Main view",
    colorModeAria: "Space Map color mode",
    sizeMetricAria: "Area size metric",
    typeFilterAria: "Content type filter",
    ageFilterAria: "Modified time filter",
    sortFilterAria: "List sorting",
    datasetFilterAria: "Synthetic dataset scale",
    allocatedPreviewDisabledTitle:
      "Scan is still running; currently showing bounded preview of discovered items",
    allocatedIncompleteTitle: "Allocated size is incomplete for the current scope",
    clearSearch: "Clear search",
    resetFilters: "Reset Filters",
    mapEmptyFiltered: "No items match the current filters. Reset type or age filters to view.",
    legendObserved: "Metadata observed",
    legendIncomplete: "Incomplete or link skipped",
    legendRealPreviewNote:
      "Area shows discovered items only; muted tones do not indicate risk or ownership",
    legendRealCompleteNote:
      "Area reflects logical size; muted tones do not indicate risk or ownership",
    legendApp: "Application",
    legendCache: "Cache",
    legendUser: "User Data",
    legendSystem: "Protected",
    legendSyntheticNote: "Physical allocation for hard-linked files is counted once",
    statusSampleReady: "Sample snapshot ready",
    statusSelectedCount: (count: number) => `${count.toLocaleString("en-US")} items selected`,
    statusSyntheticCounts: (files: string, dirs: string) => `${files} files · ${dirs} folders`,
    statusWaitingFirstResult: "Waiting for initial results",
    statusElapsed: (ms: number) => `Elapsed ${ms.toLocaleString("en-US")} ms`,
    statusLayoutPending: "Layout timing pending",
    statusReadOnlyMode: "Read-only scan",
    statusSampleMode: "Local sample",
    statusCancellingShort: "Cancelling…",
    lingeringWorkersWarning: (count: string) =>
      `${count} system reads did not return within the cancellation window. Please restart SlothSpace before scanning again.`,
    syntheticModalAria: "Sample scan simulation",
    syntheticNodeCount: (count: string) => `${count} sample nodes`,
    treemapAriaLabel: (
      focusName: string,
      visibleCount: number,
      selectedName: string,
      canDrill: boolean,
    ) =>
      `Space Map of ${focusName}, ${visibleCount} visible regions. Selected: ${selectedName}. Use arrow keys to move${canDrill ? ", Enter to drill in" : ""}, Backspace to go up.`,
    guideDrillHint: "Double-click folder to drill in",
    guideSelectHint: "Click item for details",
    guideFilesCount: (count: string) => `${count} files`,
    tileItemsCount: (count: string) => `${count} items`,
    openAccessibleList: (count: number) => `Accessible List · ${count.toLocaleString("en-US")}`,
    closeAccessibleList: "Close List",
    accessibleListAria: (focusName: string) => `Accessible file list of ${focusName}`,
    accessibleListTitle: "Scope Accessible List",
    accessibleListPage: (page: number, total: number) => `Page ${page} / ${total}`,
    prevPage: "Previous",
    nextPage: "Next",
    tooltipMetaDir: "Read-only Metadata · Folder",
    tooltipMetaLink: "Read-only Metadata · Reparse Point",
    tooltipMetaFile: "Read-only Metadata · File",
    tooltipLastModified: (dateText: string) => `Modified ${dateText}`,
    tooltipDrillHint: "Double-click to open",
    readOnlyFooterNote: "Real scan results are read-only; no files will be modified or removed.",
    readOnlyCardTitle: "Read-only Exploration",
    pathEscapedNote: "Path contains invalid UTF-16 code units; shown as explicit escaped text.",
    shortcutsButtonLabel: "Shortcuts",
    shortcutsTitle: "Keyboard Shortcuts",
    shortcutsSubtitle: "Navigate Space Map and directories without leaving the keyboard",
    shortcutsClose: "Close",
    shortcutItems: [
      { keys: ["Ctrl", "K"], label: "Focus scope search" },
      { keys: ["Ctrl", "L"], label: "Copy selected path" },
      { keys: ["["], label: "Toggle directory sidebar" },
      { keys: ["↑ ↓ ← →"], label: "Move selection across blocks" },
      { keys: ["Enter"], label: "Drill into selected folder" },
      { keys: ["Backspace"], label: "Return to parent folder" },
      { keys: ["Alt", "← / →"], label: "History back / forward" },
      { keys: ["?"], label: "Toggle keyboard shortcuts" },
    ],
    scanStatuses: {
      picking: "Waiting for Folder Selection",
      starting: "Starting Scan Task",
      preparing: "Checking Scan Scope",
      enumerating: "Reading Directory Metadata",
      aggregating: "Aggregating Scan Results",
      "cancel-requested": "Cancelling Safely…",
      completed: "Scan Completed",
      partial: "Partial Scan Completed",
      cancelled: "Scan Cancelled",
      failed: "Scan Failed",
      idle: "Waiting to Scan",
    },
    scanIssues: {
      "access-denied": "Access Denied",
      "not-found": "Disappeared During Scan",
      "changed-during-scan": "Changed During Scan",
      "reparse-point-not-followed": "Reparse Point Not Followed",
      "metadata-unavailable": "Metadata Unavailable",
      "invalid-root": "Invalid Scan Scope",
      "unsupported-root": "Unsupported Scan Scope",
      "platform-error": "Windows Platform Error",
    },
    categories: {
      application: {
        label: "Installed Application",
        desc: "Should be uninstalled via official uninstaller. User configurations and project data are preserved separately.",
      },
      cache: {
        label: "Regenerable Cache",
        desc: "Associated applications can recreate this content. First launch or opening project after cleanup may take longer.",
      },
      "user-data": {
        label: "User Data",
        desc: "Contains user-created files or configurations. SlothSpace defaults to preserving this content.",
      },
      system: {
        label: "System & Shared Component",
        desc: "Protected system or shared component. SlothSpace does not offer direct deletion.",
      },
      ordinary: {
        label: "Ordinary File",
        desc: "Can be previewed in Cleanup Basket; moved to Windows Recycle Bin upon execution.",
      },
      unknown: {
        label: "Indeterminate",
        desc: "Insufficient ownership evidence. Inspect location first; SlothSpace does not automatically flag it as junk.",
      },
    },
    sourceStates: {
      complete: "Complete Observation",
      "access-denied": "Access Denied",
      "link-not-followed": "Link Target Not Followed",
      disappeared: "Disappeared During Scan",
      "changed-during-scan": "Changed During Scan",
      "descendant-incomplete": "Descendant Incomplete",
      "metadata-unavailable": "Metadata Unavailable",
    },
    readOnlyExplanations: {
      "link-not-followed":
        "This location is a reparse point. SlothSpace recorded it without traversing target.",
      "access-denied":
        "Windows denied access; this branch is not treated as zero bytes or complete.",
      "changed-during-scan":
        "Object modified during scan; current size cannot be treated as a stable snapshot.",
      disappeared:
        "Object disappeared during scan; result records this fact without fabricating size.",
      "metadata-unavailable":
        "Partial metadata unavailable; allocated size or subtree metrics may be unknown.",
      "descendant-incomplete":
        "Directory readable, but at least one descendant was incomplete; summary is not complete.",
      default:
        "Browse filesystem metadata and reveal verified items in Explorer. Files are not modified.",
    },
    actionLabels: {
      recycle: "Move to Recycle Bin",
      "clear-cache": "Clear Cache",
      "official-uninstall": "Official Uninstall",
    },
    executionStatuses: {
      succeeded: "Moved to Recycle Bin",
      skipped: "Safely Skipped",
      failed: "Incomplete",
      cancelled: "Not Started",
      unknown: "Re-verification Needed",
      pending: "Pending",
      running: "Processing in System",
    },
    cleanup: {
      basketButton: "Cleanup Basket",
      scanNotReady: "Scan Not Ready",
      safetyPreviewPill: "Safety Preview",
      serverPreviewTitle: "Server-side Safety Preview",
      serverPreviewDesc:
        "Adding to basket sends node identifiers only. Rust re-verifies path, identity, and Space Guard rules before preview and execution.",
      inPreviewButton: "In Preview",
      blockedButton: "Blocked",
      addToPreviewButton: "Add to Preview",
      blockRootReason:
        "The scan root itself cannot be targeted. Expand and select specific files or subdirectories.",
      blockLinkReason: "Reparse points are excluded from Recycle Bin preview.",
      blockIncompleteReason:
        "This item was not completely observed. Rescan or drill into a complete subdirectory first.",
      blockUnsupportedReason: "This content category is outside ordinary Recycle Bin operations.",
      readyToPreviewHint:
        "No files are modified yet; inspect the server-side preview in Cleanup Basket next.",
      drawerAriaLabel: "Cleanup Basket Safety Preview",
      closeBackdropAria: "Close Cleanup Basket",
      contextBadge: "Cleanup Basket · Local only",
      headingResult: "Recycle Bin Result",
      headingLocked: "Ready to Move to Recycle Bin",
      headingDraft: "Preview First, Then Decide",
      summaryPreviewLabel: "Current Preview",
      summarySelectedLabel: "Selected",
      summaryExecutableCount: (count: number) => `${count} eligible`,
      summarySelectedCount: (count: number) => `${count} items`,
      summaryEstimatedMove: (bytes: string) => `Estimated ${bytes} moved from source scope.`,
      summaryRustAuthorityNote:
        "Sizes and eligibility are decided solely by the local Rust safety service during preview.",
      pendingPreviewTag: "Awaiting Server Preview",
      sizePendingCheck: "Size pending",
      removeItemAria: (name: string) => `Remove ${name}`,
      toolsAria: "Basket display options",
      filterLabel: "Filter",
      filterAria: "Filter by risk and status",
      filterAll: (count: number) => `All · ${count}`,
      filterReady: "Eligible",
      filterBlocked: "Blocked",
      filterHigh: "High Risk",
      sortLabel: "Sort",
      sortAria: "Sort basket items",
      sortRisk: "Risk First",
      sortSize: "Size First",
      sortPath: "Path",
      showingCount: (shown: number, total: number) => `Showing ${shown} / ${total}`,
      itemStatusBlocked: "Blocked",
      itemStatusRecycle: "Move to Windows Recycle Bin",
      userDataAckLabel: "I understand this may contain user data and is kept by default.",
      expand: "Expand",
      collapse: "Collapse",
      copyPath: "Copy Path",
      openLocation: "Open Location",
      openingLocation: "Opening…",
      detailCategory: "Category",
      detailRisk: "Risk",
      detailAllocatedEstimate: "Allocated Estimate",
      selectItemTitle: "Adjusts preview selection only; no files are changed",
      selectItemSrOnly: "Select this item",
      filterEmptyTitle: "No items match this filter",
      filterEmptyDesc: "Changing filters does not mutate the plan or bypass blockers.",
      safePreviewReady: "Path, object identity, and Space Guard preview complete.",
      resultCompletedTitle: "Moved to Recycle Bin",
      resultCancelledTitle: "Remaining Operations Stopped",
      resultFailedTitle: "Recycle Bin Operation Incomplete",
      resultUnknownTitle: "Outcome Requires Verification",
      resultPartialTitle: "Finished with Items to Review",
      resultCountsSummary: (succeeded, skipped, failed, cancelled, unknown) =>
        `${succeeded} succeeded, ${skipped} skipped, ${failed} failed, ${cancelled} cancelled, ${unknown} unknown.`,
      resultEstimateNote: (bytes: string) =>
        `Preview estimated ${bytes} removed from source scope; Recycle Bin usually still occupies the same volume.`,
      rescanStatusLabel: "Rescan Status",
      rescanComplete: "Complete",
      rescanIncomplete: "Incomplete",
      rescanLogicalDeltaLabel: "Source Logical Delta",
      rescanAllocatedDeltaLabel: "Source Allocated Delta",
      rescanVolumeDeltaLabel: "Volume Free Delta",
      rescanVolumeDeltaHint:
        "Positive values mean more free volume space; Recycle Bin moves are usually near 0.",
      auditDegradedWarning: "Audit log write was incomplete; please rescan before continuing.",
      rescanNoteMeasured:
        "Rescan reflects the affected scope; external system activity may still affect volume free space.",
      rescanNoteUnverified:
        "Result reflects Shell feedback only. Rescan to verify actual freed space and refresh the map.",
      resultListAria: "Per-item Recycle Bin results",
      emptyTitle: "No items selected yet",
      emptyDesc:
        "Select items from Space Map or search results; Rust decides eligibility for each item.",
      footerSafeNote: "Uses Windows Recycle Bin only; no permanent delete and no app uninstall.",
      clearButton: "Clear",
      checkingPreview: "Previewing…",
      checkPreviewButton: "Run Safety Preview",
      confirmCheckboxLabel:
        "I have reviewed each item's impact and understand they will move to Windows Recycle Bin.",
      confirmingButton: "Confirming…",
      lockPlanButton: "Lock Plan",
      lockedNote: "Plan locked; targets are re-verified again immediately before execution.",
      stopRemainingButton: "Stop Remaining Items",
      movingToRecycle: "Moving to Recycle Bin…",
      movingProgress: (done: number, total: number) =>
        `Moving to Recycle Bin (${done} / ${total})…`,
      moveToRecycleButton: "Move to Windows Recycle Bin",
      retryBlockedNote:
        "Results or audit records need verification. Rescan before creating a new plan to avoid retrying unknown items.",
      retrySafeTitle: "Create a fresh preview containing only failed, skipped, or unstarted items",
      retryUnsafeTitle: "Unknown, audit, or rescan issues remain; rescan first",
      rebuildingDraft: "Creating New Plan…",
      retryUnfinishedButton: (count: number) => `Re-preview ${count} Unfinished Items`,
      rescanNowButton: "Rescan Current Scope",
      returnToSpaceMap: "Return to Space Map",
      cancelRequestedMessage:
        "Requested stop for unstarted items; the active Shell call will finish first.",
      copiedDisplayPathMessage: "Copied display path; copying never authorizes file operations.",
      clipboardUnavailable: "System clipboard is currently unavailable.",
      fallbackError: "Cleanup service is temporarily unavailable; no files were changed.",
      retryCreatedMessage: (count: number) =>
        `Created a fresh plan for ${count} unfinished items; succeeded and unknown items were excluded.`,
      partialGuidanceNote:
        "Note: Directories containing links or inaccessible descendants are safely blocked as a whole; drill down to select complete subdirectories or files.",
      draftInboxTitle: "Pending External Cleanup Drafts (Not Executed)",
      draftInboxBadge: "External Agent Suggestion",
      draftInboxHint:
        "External suggestions carry zero execution authority; importing re-verifies identity, risk, and Space Guard in local Rust.",
      draftImportButton: "Verify & Import to Preview",
      draftImportingButton: "Verifying & Importing…",
      draftDismissButton: "Dismiss",
      draftOriginBanner: (agent: string, title: string) =>
        `External draft from ${agent} · ${title} (advisory only — verify each target manually)`,
      draftSkippedSummary: (count: number) =>
        `${count} proposed item(s) did not match the current scan identity and were safely skipped.`,
      draftReasonPrefix: "Agent note: ",
    },
  },
};

export const useI18n = (locale: Locale) => translations[locale] ?? translations.zh;
