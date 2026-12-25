// 把共享字典输出到 assets/i18n，供发布构建内嵌并在首次启动时解压给 Rust 与前端共用。

import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const packageRoot = dirname(dirname(fileURLToPath(import.meta.url)));
const localesDir = join(packageRoot, "locales");
const outputDir = join(packageRoot, "..", "..", "assets", "i18n");

await mkdir(outputDir, { recursive: true });
for (const name of await readdir(localesDir)) {
  if (!name.endsWith(".json")) {
    continue;
  }
  const content = await readFile(join(localesDir, name));
  await writeFile(join(outputDir, name), content);
}
