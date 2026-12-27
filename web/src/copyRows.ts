/**
 * The File menu's row for the kit's own format (the kit's own row, not an engine command; owner
 * decision S3, 2026-12-03): with a `.pptx` open, Save as Kition Presentation writes a `.kslide`
 * beside it. The slides open stay as they are. A `.pptx` of a `.kslide` is an export: the export
 * dialog writes it as it writes every format (KitCommon CM-F7).
 */
export const SAVE_AS_KSLIDE = 'file.saveAsKslide'

type Row = { label: string; command: string }

/** The copy rows for the slides at `path`: by its extension. */
export function copyRows(path: string, t: (key: string) => string): Row[] {
  const ext = path.slice(path.lastIndexOf('.') + 1).toLowerCase()
  if (['pptx', 'potx', 'ppsx'].includes(ext)) return [{ label: t('saveAsKslide'), command: SAVE_AS_KSLIDE }]
  return []
}

/** The copy's workspace path: in the slides' folder, named after them, with `extension`. */
export function copyPath(documentPath: string, documentName: string, extension: string): string {
  const folder = documentPath.includes('/') ? documentPath.slice(0, documentPath.lastIndexOf('/') + 1) : ''
  const own = documentPath.slice(documentPath.lastIndexOf('/') + 1) || documentName
  const stem = own.replace(/\.[^.]+$/, '').replace(/[\\/:*?"<>|]/g, '_').trim() || 'Slides'
  return `${folder}${stem}.${extension}`
}
