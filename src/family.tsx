import { createContext, useContext, useMemo, type ReactNode } from 'react';
import { ReactionsProvider } from './reactions';
import type { Family, FamilyMember, MemberId } from './types';

/** The signed-in person. */
export interface Me {
  id: MemberId;
  isOwner: boolean;
}

interface FamilyContextValue extends Family {
  me: Me;
  /** Whether the signed-in person may edit or delete what this person made. The server decides
   * for itself; this only hides buttons that would be refused. */
  canChange: (authorId: MemberId) => boolean;
  byId: ReadonlyMap<MemberId, FamilyMember>;
}

const FamilyContext = createContext<FamilyContextValue | null>(null);

export function FamilyProvider({
  family,
  me,
  children,
}: {
  family: Family;
  me: Me;
  children: ReactNode;
}) {
  const value = useMemo(
    () => ({
      ...family,
      me,
      canChange: (authorId: MemberId) => me.isOwner || me.id === authorId,
      byId: new Map(family.members.map((m) => [m.id, m])),
    }),
    [family, me],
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
