export interface PersonGroup {
  id: number;
  name: string | null;
  count?: number;
  thumbnail?: string | null;
  is_ignored?: boolean;
  is_named?: boolean;
}

export interface PersonRenameState {
  busy: boolean;
  pending: { sourceId: number; name: string; libraryId: string; matches: PersonGroup[] } | null;
  targetId: number | null;
}

// Keep async rename/confirmation state independent of sidebar pagination and selection.
export function createPersonRename(state: PersonRenameState, deps: {
  libraryId: () => string;
  rename: (id: number, name: string, libraryId: string, allowDuplicate: boolean) => Promise<any>;
  merge: (source: number, target: number, name: string, libraryId: string) => Promise<PersonGroup>;
  saved: (person: PersonGroup) => Promise<void>;
  error: (message: string) => void;
}) {
  let generation = 0;

  async function run(libraryId: string, operation: () => Promise<void>) {
    if (state.busy) return;
    const request = generation;
    state.busy = true;
    try { await operation(); }
    catch (error) {
      if (request === generation && libraryId === deps.libraryId()) deps.error(String(error));
    } finally {
      if (request === generation) state.busy = false;
    }
  }

  async function submit(sourceId: number, name: string) {
    if (state.busy || state.pending) return;
    const libraryId = deps.libraryId();
    const request = generation;
    await run(libraryId, async () => {
      const result = await deps.rename(sourceId, name, libraryId, false);
      if (request !== generation || libraryId !== deps.libraryId()) return;
      if (result.status === 'conflict') {
        state.pending = { sourceId, name, libraryId, matches: result.matches };
        state.targetId = result.matches[0]?.id ?? null;
      } else {
        await deps.saved(result.person);
      }
    });
  }

  async function confirm(merge: boolean) {
    const pending = state.pending;
    if (!pending || state.busy || pending.libraryId !== deps.libraryId()) return;
    const target = pending.matches.find(person => person.id === state.targetId);
    if (merge && !target) return;
    const request = generation;
    await run(pending.libraryId, async () => {
      const person = merge
        ? await deps.merge(pending.sourceId, target!.id, target!.name || pending.name, pending.libraryId)
        : (await deps.rename(pending.sourceId, pending.name, pending.libraryId, true)).person;
      if (request !== generation || pending.libraryId !== deps.libraryId()) return;
      state.pending = null;
      state.targetId = null;
      await deps.saved(person);
    });
  }

  function cancel() {
    if (state.busy) return;
    state.pending = null;
    state.targetId = null;
  }

  function invalidate() {
    generation++;
    state.busy = false;
    state.pending = null;
    state.targetId = null;
  }

  return { submit, confirm, cancel, invalidate };
}
