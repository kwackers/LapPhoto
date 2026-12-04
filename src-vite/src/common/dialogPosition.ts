export function fitDialogPosition(
  position: { x: number; y: number },
  dialog: { width: number; height: number },
  viewport: { width: number; height: number },
) {
  const margin = 16;
  return {
    x: Math.max(margin, Math.min(position.x, viewport.width - dialog.width - margin)),
    y: Math.max(margin, Math.min(position.y, viewport.height - dialog.height - margin)),
  };
}
