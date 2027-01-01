declare module 'node:child_process' {
  export function execFileSync(
    command: string,
    args: string[],
    options: { cwd: string; encoding: 'utf8' },
  ): string;
  export function spawnSync(
    command: string,
    args: string[],
    options: { cwd: string; stdio: 'inherit'; env: Record<string, string | undefined> },
  ): { error?: Error; status: number | null };
}

declare module 'node:fs' {
  export function mkdtempSync(prefix: string): string;
  export function renameSync(oldPath: string, newPath: string): void;
  export function writeFileSync(path: string, data: string | Uint8Array): void;
}

declare module 'node:os' {
  const os: { homedir(): string; tmpdir(): string };
  export default os;
}
