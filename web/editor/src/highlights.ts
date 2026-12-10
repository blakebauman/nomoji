import { type Extension, RangeSetBuilder, StateEffect, StateField } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView } from "@codemirror/view";

/** Lines to mark, counted from 0. */
export interface Highlight {
  from: number;
  /** The line after the last. */
  to: number;
  /** Says why they are marked. */
  label: string;
}

export const highlightLines = StateEffect.define<readonly Highlight[]>();

const field = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(marks, transaction) {
    let next = marks.map(transaction.changes);
    for (const effect of transaction.effects) {
      if (!effect.is(highlightLines)) continue;
      const { doc } = transaction.state;
      const labels = new Map<number, string>();
      for (const { from, to, label } of effect.value) {
        for (let line = from; line < Math.min(to, doc.lines); line++) {
          if (!labels.has(line)) labels.set(line, label);
        }
      }
      const builder = new RangeSetBuilder<Decoration>();
      for (const [line, label] of [...labels].sort(([a], [b]) => a - b)) {
        const { from } = doc.line(line + 1);
        builder.add(
          from,
          from,
          Decoration.line({ class: "cm-agent", attributes: { title: label } }),
        );
      }
      next = builder.finish();
    }
    return next;
  },
  provide: (field) => EditorView.decorations.from(field),
});

/** Shows the lines that `highlightLines` marks. */
export const highlights: Extension = field;
