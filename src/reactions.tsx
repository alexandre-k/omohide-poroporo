import {
  createContext,
  useContext,
  useEffect,
  useState,
  useSyncExternalStore,
  type ReactNode,
} from 'react';
import { api } from './api/client';
import { ReactionStore } from './utils/reactions';

const ReactionsContext = createContext<ReactionStore | null>(null);

export function ReactionsProvider({ children }: { children: ReactNode }) {
  const [store] = useState(() => new ReactionStore(api));
  return <ReactionsContext.Provider value={store}>{children}</ReactionsContext.Provider>;
}

/** The hearts and comments of one photo; `reactions` is empty until the server has answered. */
export function useReactions(momentId: string) {
  const store = useContext(ReactionsContext);
  if (!store) throw new Error('useReactions needs a ReactionsProvider');
  const reactions = useSyncExternalStore(store.subscribe, () => store.get(momentId));
  useEffect(() => store.load(momentId), [store, momentId]);
  return { store, reactions };
}
