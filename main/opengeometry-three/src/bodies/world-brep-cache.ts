import { call } from '../kernel/kernel-session';
import { WORLD_BREP_CACHE_CHARS } from '../limits';
import type { Runtime, WorldBrepCache } from '../runtime/runtime-state';

export function worldBrepText(state: Runtime, label: string, ogId: string): string {
  const key = call(label, () => state.graph.worldBrepKey(ogId));
  const cache = state.worldBreps;
  const cached = cache.entries.get(ogId);
  if (cached?.key === key) {
    cache.entries.delete(ogId);
    cache.entries.set(ogId, cached);
    return cached.text;
  }
  const text = call(label, () => state.graph.worldBrep(ogId));
  forgetWorldBrep(state, ogId);
  if (text.length <= WORLD_BREP_CACHE_CHARS) keep(cache, ogId, { key, text });
  return text;
}

export function forgetWorldBrep(state: Runtime, ogId: string): void {
  const entry = state.worldBreps.entries.get(ogId);
  if (!entry) return;
  state.worldBreps.entries.delete(ogId);
  state.worldBreps.chars -= entry.text.length;
}

function keep(cache: WorldBrepCache, ogId: string, entry: { key: string; text: string }): void {
  cache.entries.set(ogId, entry);
  cache.chars += entry.text.length;
  for (const [id, oldest] of cache.entries) {
    if (cache.chars <= WORLD_BREP_CACHE_CHARS) return;
    cache.entries.delete(id);
    cache.chars -= oldest.text.length;
  }
}
