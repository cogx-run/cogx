// 宿主内嵌弹窗统一基础样式：Dialog 与 AlertDialog 共用同一套遮罩、面板与关闭按钮外观。
// 层级约束：遮罩与面板都在 z-50，低于宿主标题栏的 z-100，保证弹窗打开期间标题栏始终可操作。

/// 遮罩层样式：统一全屏遮罩动画与半透明底色；只遮挡页面内容，不拦截标题栏。
export const DIALOG_OVERLAY_CLASS =
  "data-[state=open]:animate-in data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 fixed inset-0 z-50 bg-black/80 pointer-events-auto";

/// 面板样式：统一居中、宽度、圆角、边框、内边距与阴影。
export const DIALOG_CONTENT_CLASS =
  "bg-background data-[state=open]:animate-in data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 data-[state=closed]:zoom-out-95 data-[state=open]:zoom-in-95 fixed top-[50%] left-[50%] z-50 grid w-full max-w-[calc(100%-2rem)] translate-x-[-50%] translate-y-[-50%] gap-4 rounded-lg border p-6 shadow-lg duration-200 sm:max-w-lg pointer-events-auto";

/// 右上角关闭按钮样式：统一尺寸、位置、悬停与聚焦外观。
export const DIALOG_CLOSE_BUTTON_CLASS =
  "cogx-hover ring-offset-background focus:ring-ring absolute top-3 right-3 flex size-7 items-center justify-center rounded-md text-muted-foreground focus:ring-2 focus:ring-offset-2 focus:outline-hidden disabled:pointer-events-none [&_svg]:pointer-events-none [&_svg]:shrink-0";
