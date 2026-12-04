export interface FolderRule { path: string; included: boolean }
export type FolderState = 'included' | 'excluded' | 'partial';

export function withinFolder(path: string, ancestor: string): boolean {
  return ancestor === '' || path === ancestor || path.startsWith(ancestor + '/');
}

export function folderIncluded(rules: FolderRule[], path: string): boolean {
  let included = true;
  let length = -1;
  for (const rule of rules) {
    if (withinFolder(path, rule.path) && rule.path.length > length) {
      included = rule.included;
      length = rule.path.length;
    }
  }
  return included;
}

export function normalizeFolderRules(rules: FolderRule[]): FolderRule[] {
  const sorted = [...rules].sort((a, b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
  const result: FolderRule[] = [{ path: '', included: true }];
  for (const rule of sorted) {
    if (!rule.path) result[0] = { ...rule };
    else if (folderIncluded(result, rule.path) !== rule.included) result.push({ ...rule });
  }
  return result;
}

export function folderRulesForAlbum(album: { folder_rules?: FolderRule[]; excluded_folders?: string[] } | null): FolderRule[] {
  return normalizeFolderRules(album?.folder_rules?.length ? album.folder_rules
    : (album?.excluded_folders || []).map(path => ({ path, included: false })));
}

export function folderState(rules: FolderRule[], path: string): FolderState {
  const included = folderIncluded(rules, path);
  if (rules.some(rule => rule.path !== path && withinFolder(rule.path, path) && rule.included !== included)) return 'partial';
  return included ? 'included' : 'excluded';
}

// Choosing a branch applies to all its contents, including folders discovered later.
export function setFolderIncluded(rules: FolderRule[], path: string, included: boolean): FolderRule[] {
  return normalizeFolderRules([...rules.filter(rule => !withinFolder(rule.path, path)), { path, included }]);
}
