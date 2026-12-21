// 注入包组装：把暂存文件中的静态资源转成 Blob URL，整理样式、模板与脚本顺序。

import { decodeText, replacePlaceholders, toArrayBuffer } from "@src/injection/helpers";
import type { IncomingFile, PreparedPackage, PreparedScript, UrlApi } from "@src/injection/types";

// 把文件列表准备成可挂载的包：建 Blob URL、改写占位、整理样式/模板/脚本。
export function preparePackage(
  id: string,
  shadow: boolean,
  files: IncomingFile[],
  urlApi: UrlApi | null,
): PreparedPackage {
  const assets: Record<string, string> = {};
  const blobUrls: string[] = [];
  try {
    for (const file of files) {
      if (file.role !== "asset") {
        continue;
      }
      if (urlApi === null) {
        throw new Error("URL.createObjectURL is unavailable");
      }
      const blob = new Blob([toArrayBuffer(file.bytes)], {
        type: file.mediaType === "" ? "application/octet-stream" : file.mediaType,
      });
      const url = urlApi.createObjectURL(blob);
      blobUrls.push(url);
      assets[file.path] = url;
    }
    const sorted = [...files].sort((left, right) => left.order - right.order);
    const styleTexts: string[] = [];
    let templateText = "";
    const scripts: PreparedScript[] = [];
    for (const file of sorted) {
      if (file.role === "style") {
        styleTexts.push(replacePlaceholders(decodeText(file.bytes), assets));
        continue;
      }
      if (file.role === "template") {
        templateText += replacePlaceholders(decodeText(file.bytes), assets);
        continue;
      }
      if (file.role === "script") {
        scripts.push({ source: decodeText(file.bytes), mode: file.scriptMode });
      }
    }
    return { id, shadow, assets, styleTexts, templateText, scripts, blobUrls };
  } catch (error) {
    if (urlApi !== null) {
      for (const url of blobUrls) {
        try {
          urlApi.revokeObjectURL(url);
        } catch {
          // 撤销失败不影响错误上抛。
        }
      }
    }
    throw error;
  }
}
