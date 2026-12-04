export interface FaceRegion { x: number; y: number; width: number; height: number }
export interface FacePhotoContext { face_id: number; file: any; region: FaceRegion | null }

export function contextMatchesFace(context: FacePhotoContext, face: { id: number; file_id: number }) {
  return context?.face_id === face.id && context?.file?.id === face.file_id;
}

// The enclosing layer shares the image's transform, so compensate stroke width for zoom.
export function faceHighlightStyle(region: FaceRegion | null | undefined, scale: number) {
  if (!region || ![region.x, region.y, region.width, region.height].every(Number.isFinite)
    || region.width <= 0 || region.height <= 0) return null;
  const left = Math.max(0, region.x), top = Math.max(0, region.y);
  const right = Math.min(1, region.x + region.width), bottom = Math.min(1, region.y + region.height);
  if (right <= left || bottom <= top) return null;
  const zoom = Number.isFinite(scale) && scale > 0 ? scale : 1;
  return {
    left: `${left * 100}%`, top: `${top * 100}%`, width: `${(right - left) * 100}%`, height: `${(bottom - top) * 100}%`,
    border: `${3 / zoom}px solid #facc15`, boxShadow: `0 0 0 ${1 / zoom}px #111827`, borderRadius: `${2 / zoom}px`,
  };
}
