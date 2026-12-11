export interface ReviewFace {
  id: number;
  file_id: number;
  file_name: string;
  person_id: number | null;
  person_name: string | null;
  confirmed: boolean;
  revision: number;
  similarity: number | null;
  is_not_face: boolean;
}
export function faceEdit(face: ReviewFace, action: string, person?: { id: number; name?: string | null }, newName?: string) {
  return {
    faceId: face.id, expectedPersonId: face.person_id, revision: face.revision, action,
    personId: person?.id ?? null, expectedName: person ? (person.name || '') : null,
    newName: newName?.trim() || null,
  };
}
export type FaceReviewEdit = ReturnType<typeof faceEdit>;
export const MAX_FACE_REVIEW_EDITS = 1000;

export interface ReviewPerson {
  id: number;
  name: string | null;
  is_ignored?: boolean;
  count?: number | null;
  unconfirmed_count?: number;
}
export interface ReviewPeopleView { sort: number; filter: string; search: string }

// Pick neighbours from the old order, allowing for other removed identities.
// Newly added matching people are a fallback when the old view has no survivors.
export function personAfterIgnore(before: ReviewPerson[], after: ReviewPerson[], id: number) {
  const remaining = after.filter(person => person.id !== id);
  const index = before.findIndex(person => person.id === id);
  const byId = new Map(remaining.map(person => [person.id, person]));
  for (const person of [...before.slice(index + 1), ...before.slice(0, Math.max(0, index)).reverse()]) {
    if (byId.has(person.id)) return byId.get(person.id);
  }
  return remaining[Math.min(Math.max(0, index), remaining.length - 1)];
}

// Keep thumbnail decoding bounded and discard late responses after a page/library change.
export async function loadFaceThumbnails(
  faces: ReviewFace[], fetch: (id: number) => Promise<string | null>,
  current: () => boolean, received: (id: number, data: string) => void,
) {
  let next = 0;
  const worker = async () => {
    while (current() && next < faces.length) {
      const face = faces[next++];
      try {
        const data = await fetch(face.id);
        if (current() && data) received(face.id, data);
      } catch { /* A missing cached crop must not prevent correction. */ }
    }
  };
  await Promise.all(Array.from({ length: Math.min(3, faces.length) }, worker));
}
