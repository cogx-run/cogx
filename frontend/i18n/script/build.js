// 把共享字典输出到 assets/i18n，供发布构建内嵌并在首次启动时解压给 Rust 与前端共用。

import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const packageRoot = dirname(dirname(fileURLToPath(import.meta.url)));
const locales_dir = join(packageRoot, "locales");
const output_dir = join(packageRoot, "..", "..", "assets", "i18n");

await mkdir(output_dir, { recursive: true });
for (const name of await readdir(locales_dir)) {
  if (!name.endsWith(".json")) {
    continue;
  }
  const content = await readFile(join(locales_dir, name));
  await writeFile(join(output_dir, name), content);
}
