import { useSyncExternalStore } from 'react';
import type { MomentPager, MomentPagesState } from './momentPages';

export function useMomentPages(pager: MomentPager): MomentPagesState {
  return useSyncExternalStore(pager.subscribe, pager.getState);
}
