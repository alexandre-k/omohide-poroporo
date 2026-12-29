import { createContext, useContext, useMemo, type ReactNode } from 'react';
import { ReactionsProvider } from './reactions';
import type { Family, FamilyMember, MemberId } from './types';

interface FamilyContextValue extends Family {
  byId: ReadonlyMap<MemberId, FamilyMember>;
}

const FamilyContext = createContext<FamilyContextValue | null>(null);

export function FamilyProvider({ family, children }: { family: Family; children: ReactNode }) {
  const value = useMemo(
    () => ({ ...family, byId: new Map(family.members.map((m) => [m.id, m])) }),
    [family],
  );
  return (
    <FamilyContext.Provider value={value}>
      <ReactionsProvider>{children}</ReactionsProvider>
    </FamilyContext.Provider>
  );
}

/** The signed-in person's family, as the server returned it. */
export function useFamily(): FamilyContextValue {
  const value = useContext(FamilyContext);
  if (!value) throw new Error('useFamily needs a FamilyProvider');
  return value;
}
