export interface Article {
  dictionary: string;
  headword: string;
  /** The article as HTML. */
  definition: string;
  /** The article as plain text. */
  text: string;
}

export interface Suggestion {
  word: string;
  /** A "did you mean" word, not a prefix match. */
  fuzzy: boolean;
}

export interface RunOptions {
  /** Extra environment, e.g. { DICTZ_DATA_DIR: "/tmp/my-dictz" }. */
  env?: Record<string, string>;
}

export const version: string;

/** The dictz program to run (DICTZ_BINARY, else the downloaded one), or null. */
export function binaryPath(): string | null;
/** Download the program for this computer from the GitHub release; resolves to its path. */
export function download(options?: { quiet?: boolean }): Promise<string>;
/** The program's path, downloading it first when needed. */
export function ensureBinary(options?: { quiet?: boolean }): Promise<string>;

export function run(args: string[], options?: RunOptions): Promise<{ stdout: string; stderr: string }>;

export function lookup(
  word: string,
  options?: RunOptions & {
    dict?: string | string[];
    limit?: number;
    prefix?: boolean;
    fuzzy?: boolean;
    /** Record the word in dictz's history (default false). */
    history?: boolean;
  },
): Promise<Article[]>;

export function suggest(
  prefix: string,
  options?: RunOptions & { limit?: number; fuzzy?: boolean },
): Promise<Suggestion[]>;

/** "Did you mean" words for a word no dictionary has, the likeliest first. */
export function near(
  word: string,
  options?: RunOptions & { limit?: number; cutoff?: number },
): Promise<Array<{ word: string; score: number }>>;

export function dictionaries(options?: RunOptions): Promise<Array<Record<string, unknown>>>;

export function add(path: string, options?: RunOptions): Promise<string>;

export function say(
  text: string,
  options?: RunOptions & { lang?: string; output?: string; speed?: number },
): Promise<void>;
