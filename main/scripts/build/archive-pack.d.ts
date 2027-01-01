declare module 'node:child_process' {
  export function execFileSync(command: string, args: string[], options: {
    cwd: string;
    encoding: 'utf8';
    env: Record<string, string | undefined>;
  }): string;
}

declare module 'node:fs' {
  export function mkdtempSync(prefix: string): string;
}

declare module 'node:os' {
  export function tmpdir(): string;
}
