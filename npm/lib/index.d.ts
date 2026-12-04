export interface Options {
  theme?: "dark" | "light";
  aspect?: "16:9" | "1:1" | "9:16";
  fps?: number;
  /** Short side in pixels. */
  res?: number;
  /** Time in seconds. */
  at?: number;
  cols?: number;
  max?: number;
  size?: number;
  title?: string;
}

export interface RenderOptions extends Options {
  format?: "gif" | "apng" | "png" | "svg" | "html";
}

export class MathreelError extends Error {
  line?: number;
  column?: number;
  hint?: string;
  report?: string;
}

export function spec(): string;
export function version(): string;
export function check(script: string, o?: Options): any;
export function render(script: string, o?: RenderOptions): Buffer;
export function frame(script: string, at: number, o?: Options): Buffer;
export function preview(script: string, o?: Options): Buffer;
export function inspect(script: string, at: number, o?: Options): any;
export function lint(script: string, o?: Options): { ok: boolean; issues: any[] };
export function tex(formula: string, o?: Options): Buffer;
export function frameTimes(script: string, o?: Options): number[];
export function rgba(at: number, o?: Options): Buffer;
export function call(request: object): Buffer;
