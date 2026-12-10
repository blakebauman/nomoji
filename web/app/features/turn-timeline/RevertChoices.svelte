<script lang="ts">
  import type { ConflictKind, RevertFile, RevertInfo, RevertResolution } from "@nomoji/ipc";
  import { title } from "../../workspace/paths";
  import { type ChunkChoice, mergedText, nearby } from "./merge";

  /** Asks the user about the parts of a revert that NOMOJI must not guess. */
  const {
    plan,
    busy,
    oncancel,
    onconfirm,
  }: {
    plan: RevertInfo;
    busy: boolean;
    oncancel: () => void;
    onconfirm: (resolutions: Map<string, RevertResolution>) => void;
  } = $props();

  /** By file, then by chunk. */
  let chunkChoices = $state<Record<string, (ChunkChoice | undefined)[]>>({});
  let fileChoices = $state<Record<string, "keep" | "earlier" | undefined>>({});

  const conflicts = $derived(plan.files.filter(({ action }) => action.kind === "conflict"));
  const unavailable = $derived(plan.files.filter(({ action }) => action.kind === "unavailable"));
  const renamed = $derived(plan.files.filter(({ nameTaken }) => nameTaken));
  const rest = $derived(
    plan.files.filter(({ action }) => action.kind === "trash" || action.kind === "restore").length,
  );

  const QUESTIONS: Record<ConflictKind, { what: string; keep: string; earlier: string }> = {
    edited: {
      what: "has changed since, so its earlier version would replace newer changes.",
      keep: "Keep it as it is now",
      earlier: "Go back to the version before this turn",
    },
    editedSinceCreated: {
      what: "was created by this turn, and has changed since.",
      keep: "Keep it",
      earlier: "Move it to the trash",
    },
    deleted: {
      what: "was changed by this turn, and has been deleted since.",
      keep: "Leave it deleted",
      earlier: "Bring back the version before this turn",
    },
    replaced: {
      what: "is gone, and there is now another file with its name.",
      keep: "Keep the file that is there now",
      earlier: "Replace it with the version before this turn",
    },
  };

  function resolution({ path, action }: RevertFile): RevertResolution | null {
    if (action.kind === "conflict" && action.chunks.length) {
      const text = mergedText(action.chunks, chunkChoices[path] ?? []);
      return text === null ? null : { kind: "text", text };
    }
    const choice = fileChoices[path];
    return choice ? { kind: choice } : null;
  }

  const undecided = $derived(conflicts.filter((file) => resolution(file) === null).length);

  function choose(path: string, index: number, choice: ChunkChoice) {
    const choices = [...(chunkChoices[path] ?? [])];
    choices[index] = choice;
    chunkChoices[path] = choices;
  }

  function confirm() {
    const resolutions = new Map<string, RevertResolution>();
    for (const file of conflicts) {
      const found = resolution(file);
      if (!found) return;
      resolutions.set(file.path, found);
    }
    onconfirm(resolutions);
  }
</script>

<div class="scroll">
  <p class="intro">
    {#if conflicts.length}
      Some of this has changed since. Choose what to keep, and nothing is written until you revert.
    {:else}
      Not everything can go back to how it was.
    {/if}
  </p>

  {#each conflicts as file (file.path)}
    {#if file.action.kind === "conflict"}
      {@const { chunks, conflict } = file.action}
      {@const question = QUESTIONS[conflict]}
      <section aria-label={title(file.path)}>
        <h3 title={file.path}>{title(file.path)}</h3>
        {#if chunks.length}
          {#each chunks as chunk, index}
            {#if chunk.kind === "conflict"}
              {@const choice = chunkChoices[file.path]?.[index]}
              {@const above = chunks[index - 1]}
              {@const below = chunks[index + 1]}
              <div class="conflict">
                {#if above?.kind === "merged"}<pre class="context">{nearby(above.text, "last")}</pre>{/if}
                <div class="versions">
                  <div>
                    <h4>Before this turn</h4>
                    <pre>{chunk.before || "(nothing)"}</pre>
                  </div>
                  <div>
                    <h4>After this turn</h4>
                    <pre>{chunk.after || "(nothing)"}</pre>
                  </div>
                  <div>
                    <h4>Now</h4>
                    <pre>{chunk.now || "(nothing)"}</pre>
                  </div>
                </div>
                {#if below?.kind === "merged"}<pre class="context">{nearby(below.text, "first")}</pre>{/if}
                <div class="choices" role="radiogroup" aria-label="What to keep">
                  <label>
                    <input
                      type="radio"
                      name="{file.path}:{index}"
                      checked={choice?.kind === "now"}
                      onchange={() => choose(file.path, index, { kind: "now" })}
                    />
                    Keep what's there now
                  </label>
                  <label>
                    <input
                      type="radio"
                      name="{file.path}:{index}"
                      checked={choice?.kind === "before"}
                      onchange={() => choose(file.path, index, { kind: "before" })}
                    />
                    Go back to before this turn
                  </label>
                  <label>
                    <input
                      type="radio"
                      name="{file.path}:{index}"
                      checked={choice?.kind === "own"}
                      onchange={() =>
                        choose(file.path, index, {
                          kind: "own",
                          text: chunk.now.replaceAll("\r\n", "\n").replace(/\n$/, ""),
                        })}
                    />
                    Write it myself
                  </label>
                </div>
                {#if choice?.kind === "own"}
                  <textarea
                    aria-label="Your version"
                    rows={Math.min(10, choice.text.split("\n").length + 1)}
                    value={choice.text}
                    oninput={(event) =>
                      choose(file.path, index, { kind: "own", text: event.currentTarget.value })}
                  ></textarea>
                {/if}
              </div>
            {/if}
          {/each}
        {:else}
          <p>This note {question.what}</p>
          <div class="choices" role="radiogroup" aria-label="What to do with {title(file.path)}">
            <label>
              <input type="radio" name={file.path} value="keep" bind:group={fileChoices[file.path]} />
              {question.keep}
            </label>
            <label>
              <input type="radio" name={file.path} value="earlier" bind:group={fileChoices[file.path]} />
              {question.earlier}
            </label>
          </div>
        {/if}
      </section>
    {/if}
  {/each}

  {#each renamed as file (file.path)}
    <p>“{title(file.path)}” keeps its name, because another file has its old one.</p>
  {/each}
  {#each unavailable as file (file.path)}
    <p>“{title(file.path)}” stays as it is, because its earlier version wasn't kept.</p>
  {/each}
  {#if rest}
    <p>{rest === 1 ? "1 file goes" : `${rest} files go`} back without any conflict.</p>
  {/if}
</div>

<footer>
  {#if undecided}<span>{undecided === 1 ? "1 file needs" : `${undecided} files need`} a choice</span>{/if}
  <button class="button" onclick={oncancel}>Cancel</button>
  <button class="button main" disabled={busy || undecided > 0} onclick={confirm}>Revert turn</button>
</footer>

<style>
  .scroll {
    flex: 1;
    min-height: 0;
    padding: 16px 24px 32px;
    overflow-y: auto;
  }

  p {
    max-width: 70ch;
    margin: 0 0 10px;
  }

  .intro {
    margin-bottom: 18px;
  }

  section {
    margin-bottom: 24px;
  }

  h3 {
    margin: 0 0 6px;
    font-size: 14px;
  }

  h4 {
    margin: 0 0 4px;
    color: var(--muted);
    font-size: 12px;
    font-weight: 500;
  }

  .conflict {
    margin-bottom: 18px;
  }

  .versions {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: 10px;
  }

  .versions > div {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  pre {
    flex: 1;
    margin: 0;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    font: 12.5px / 1.55 var(--mono);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .context {
    margin: 6px 0;
    padding: 0 10px;
    border: 0;
    color: var(--muted);
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 18px;
    margin: 10px 0;
  }

  label {
    display: flex;
    gap: 6px;
    align-items: center;
  }

  input {
    margin: 0;
    accent-color: var(--accent);
  }

  input:focus-visible {
    outline-offset: 2px;
  }

  footer {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: end;
    gap: 8px;
    padding: 10px 24px;
    border-top: 1px solid var(--line);
  }

  footer span {
    margin-right: auto;
    color: var(--muted);
  }
</style>
