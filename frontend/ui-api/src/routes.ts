// 宿主 ui-api 路由：直接由 Rust 生成的宿主事件表按「域.动作」推导命名空间，不维护第二份手写路由表。

import type { HostEventMap } from "@cogx/shared/types/host_events";
import { HOST_EVENT_NAMES } from "@cogx/shared/types/host_events";

/// 宿主事件名：`<域>.<动作>`。
type HostEventName = keyof HostEventMap;

/// 单个事件调用签名：无参事件省略入参，全可选入参允许省略，必填入参必须传入。
export type MethodArgs<Data> = [Data] extends [void]
  ? []
  : {} extends Data
    ? [data?: Data]
    : [data: Data];

/// 由事件映射推导出的强类型调用函数。
export type MethodFn<Method extends HostEventName> = (
  ...args: MethodArgs<HostEventMap[Method]["data"]>
) => Promise<HostEventMap[Method]["result"]>;

/// 把联合类型折叠成交叉类型，用于把每个 `域.动作` 合并成完整的路由树。
type UnionToIntersection<Value> = (Value extends unknown ? (value: Value) => void : never) extends (
  value: infer Intersection,
) => void
  ? Intersection
  : never;

/// 单个事件名展开出的两层路由片段；不含点号的事件名会被类型系统排除。
type DomainRoute<Name extends HostEventName> = Name extends `${infer Domain}.${infer Action}`
  ? { readonly [Key in Domain]: { readonly [Key2 in Action]: Name } }
  : never;

/// 宿主 ui-api 路由树类型：域为第一层键，动作为第二层键，叶子为完整事件名。
export type RouteTree = UnionToIntersection<DomainRoute<HostEventName>>;

/// 由路由树递归推导的运行时 API 类型。
export type ApiFromRoutes<Tree> = {
  readonly [Key in keyof Tree]: Tree[Key] extends HostEventName
    ? MethodFn<Tree[Key]>
    : Tree[Key] extends object
      ? ApiFromRoutes<Tree[Key]>
      : never;
};

// 从生成的事件名清单装配两层路由树；域内动作保持清单中的声明顺序。
function buildRoutes(): RouteTree {
  const tree: Record<string, Record<string, string>> = {};
  for (const name of HOST_EVENT_NAMES) {
    const separator = name.indexOf(".");
    if (separator <= 0 || separator === name.length - 1) {
      continue;
    }
    const domain = name.slice(0, separator);
    const action = name.slice(separator + 1);
    const group = tree[domain] ?? {};
    group[action] = name;
    tree[domain] = group;
  }
  return tree as unknown as RouteTree;
}

/// 宿主 ui-api 路由表：由 `HOST_EVENT_NAMES` 在模块加载时推导。
export const routes: RouteTree = buildRoutes();
