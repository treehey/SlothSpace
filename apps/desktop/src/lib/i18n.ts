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
  },
};

export const useI18n = (locale: Locale) => translations[locale] ?? translations.zh;
