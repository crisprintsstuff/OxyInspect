import { readFile } from "node:fs/promises";
import validator from "gltf-validator";

const files = process.argv.slice(2);
if (files.length === 0) {
  console.error("Usage: node tools/validate-gltf/validate.mjs file.glb […]");
  process.exitCode = 2;
}

for (const file of files) {
  const report = await validator.validateBytes(await readFile(file), { maxIssues: 50 });
  const { numErrors, numWarnings, messages } = report.issues;
  console.log(`${file}  ${numErrors} errors, ${numWarnings} warnings`);
  for (const message of messages.filter(({ severity }) => severity <= 1)) {
    console.log(`  ${message.code} ${message.pointer ?? ""} ${message.message}`);
  }
  if (numErrors || numWarnings) process.exitCode = 1;
}
