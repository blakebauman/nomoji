/** What the layout's worker is told. */
export type ToLayout =
  | {
      kind: "start";
      /** Goes up with each start. */
      version: number;
      count: number;
      links: Uint32Array;
      /** Where each node was: see `Layout`. */
      start: Float32Array;
      /** Whether to say how it is going, and not only the result. */
      animate: boolean;
    }
  | { kind: "hold"; node: number; x: number; y: number }
  | { kind: "letGo" };

/** Where everything is: two numbers for each node. */
export interface FromLayout {
  version: number;
  at: Float32Array;
}
