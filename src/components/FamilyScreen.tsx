import { useEffect, useState } from 'react';
import { api } from '../api/client';
import { personRemoval, personRestoration } from '../deletion';
import { useFamily } from '../family';
import { needsReading } from '../reading';
import type { DeleteRequest, People, Person } from '../types';
import { Icon } from './Icon';
import { PersonModal } from './PersonModal';
import { SafeImage } from './SafeImage';

interface FamilyScreenProps {
  onBack: () => void;
  /** Asks first. Removing somebody and putting them back both go through here. */
  onRequest: (request: DeleteRequest) => void;
  /** Everything that shows the family has to load again. */
  onChanged: (people: People) => void;
}

export function FamilyScreen({ onBack, onRequest, onChanged }: FamilyScreenProps) {
  const { me } = useFamily();
  const [people, setPeople] = useState<People | null>(null);
  const [failed, setFailed] = useState(false);
  /** 'new', or whom to edit. */
  const [editing, setEditing] = useState<Person | 'new' | null>(null);

  useEffect(() => {
    api
      .getPeople()
      .then(setPeople)
      .catch(() => setFailed(true));
  }, []);

  const handleChanged = (changed: People) => {
    setPeople(changed);
    onChanged(changed);
  };

  return (
    <>
      <FamilyList
        people={people}
        failed={failed}
        myId={me.id}
        onBack={onBack}
        onAdd={() => setEditing('new')}
        onEdit={setEditing}
        onRestore={(person) => onRequest(personRestoration(person, handleChanged))}
      />
      {editing && (
        <PersonModal
          person={editing === 'new' ? null : editing}
          isMe={editing !== 'new' && editing.id === me.id}
          onSave={async (input) =>
            handleChanged(
              editing === 'new'
                ? await api.addPerson(input)
                : await api.updatePerson(editing.id, input),
            )
          }
          onRemove={() => {
            if (editing === 'new') return;
            setEditing(null);
            onRequest(personRemoval(editing, handleChanged));
          }}
          onClose={() => setEditing(null)}
        />
      )}
    </>
  );
}

function describe(person: Person, isMe: boolean): string {
  const role =
    person.role === 'owner' ? 'オーナー' : person.role === 'member' ? 'メンバー' : 'ログインしない';
  if (isMe) return `${role} · あなた`;
  return person.role === 'album' || person.joined ? role : `${role} · まだ参加していません`;
}

interface FamilyListProps {
  people: People | null;
  failed: boolean;
  myId: string;
  onBack: () => void;
  onAdd: () => void;
  onEdit: (person: Person) => void;
  onRestore: (person: Person) => void;
}

export function FamilyList({
  people,
  failed,
  myId,
  onBack,
  onAdd,
  onEdit,
  onRestore,
}: FamilyListProps) {
  const waiting = people?.members.filter((p) => p.role !== 'album' && !p.joined) ?? [];
  const unread = people?.members.filter((p) => !p.reading && needsReading(p.shortName)) ?? [];
  const listClass =
    'bg-light-surface-container-lowest border border-light-outline-variant rounded-md divide-y divide-light-outline-variant shadow-sm';

  return (
    <section
      aria-labelledby="family-heading"
      className="flex flex-col gap-gutter-lg max-w-2xl animate-surface-enter"
    >
      <button
        type="button"
        onClick={onBack}
        className="self-start inline-flex items-center gap-gutter-xs h-11 text-light-primary font-label text-label-lg hover:underline whitespace-nowrap"
      >
        <Icon name="arrow_back" size={20} />
        <span>アルバムに戻る</span>
      </button>

      <div className="flex flex-col gap-gutter-xs">
        <h2 id="family-heading" className="font-headline text-headline-md text-light-on-surface">
          家族
        </h2>
        <p className="font-body text-body-md text-light-on-surface-variant text-pretty">
          名前を押すと、編集したり、家族から外したりできます。ここを変えられるのはオーナーだけです。
        </p>
      </div>

      {!people ? (
        <p
          role={failed ? 'alert' : undefined}
          className={`${listClass} px-gutter-lg py-gutter-md font-body text-body-md text-light-on-surface-variant`}
        >
          {failed ? '家族を読み込めませんでした。画面を開き直してください。' : '読み込み中...'}
        </p>
      ) : (
        <>
          {unread.length > 0 && (
            <div className="bg-light-surface-container rounded-lg px-gutter-lg py-gutter-md flex flex-col gap-gutter-xs font-body text-body-md text-light-on-surface text-pretty">
              <p className="font-title text-title-sm">あいうえお順に並べるには</p>
              <p>
                {unread.map((p) => p.shortName).join('・')}
                は、読み方がわからないので最後に並んでいます。名前を押して、よみがなを入れてください。
              </p>
            </div>
          )}

          <div className={listClass}>
            {people.members.map((person) => (
              <button
                key={person.id}
                type="button"
                onClick={() => onEdit(person)}
                aria-label={`${person.shortName}を編集`}
                className="w-full px-gutter-lg py-gutter-md flex items-center justify-between gap-gutter-md text-left hover:bg-light-surface-container-low transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-light-primary"
              >
                <PersonLabel person={person} detail={describe(person, person.id === myId)} />
                <Icon name="edit" size={20} className="text-light-primary" />
              </button>
            ))}
          </div>

          <button
            type="button"
            onClick={onAdd}
            className="w-full inline-flex items-center justify-center gap-gutter-sm h-12 px-gutter-lg rounded-full bg-light-primary text-light-on-primary font-label text-label-lg hover:bg-light-primary-container transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary focus-visible:ring-offset-2"
          >
            <Icon name="person_add" size={20} />
            <span>家族を追加</span>
          </button>

          {waiting.length > 0 && (
            <div className="bg-light-surface-container rounded-lg px-gutter-lg py-gutter-md flex flex-col gap-gutter-xs font-body text-body-md text-light-on-surface text-pretty">
              <p className="font-title text-title-sm">
                {waiting.map((p) => p.shortName).join('・')}に参加してもらうには
              </p>
              <p>
                このアルバムのアドレスと、家族の招待コードを伝えてください。LINEでログインして自分の名前を選ぶと、参加できます。
              </p>
            </div>
          )}

          {people.removed.length > 0 && (
            <div className="flex flex-col gap-gutter-sm pt-gutter-md">
              <h3 className="font-headline text-headline-sm text-light-on-surface">
                家族から外した人
              </h3>
              <p className="font-body text-body-sm text-light-on-surface-variant text-pretty">
                アルバムは表示されず、ログインもできません。写真や動画は残っています。
              </p>
              <div className={listClass}>
                {people.removed.map((person) => (
                  <div
                    key={person.id}
                    className="px-gutter-lg py-gutter-md flex items-center justify-between gap-gutter-md"
                  >
                    <PersonLabel person={person} />
                    <button
                      type="button"
                      onClick={() => onRestore(person)}
                      aria-label={`${person.shortName}を家族に戻す`}
                      className="shrink-0 h-11 px-gutter-lg rounded-full bg-light-surface-container-low text-light-primary border border-light-outline-variant font-label text-label-md hover:border-light-primary transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-light-primary"
                    >
                      戻す
                    </button>
                  </div>
                ))}
              </div>
            </div>
          )}
        </>
      )}
    </section>
  );
}

function PersonLabel({ person, detail }: { person: Person; detail?: string }) {
  return (
    <span className="flex items-center gap-gutter-md min-w-0">
      <SafeImage
        src={person.avatar}
        alt=""
        fallbackLabel={person.shortName.slice(0, 1)}
        className="w-11 h-11 rounded-full object-cover border border-light-outline-variant shrink-0"
      />
      <span className="flex flex-col min-w-0">
        <span className="font-title text-title-md text-light-on-surface truncate">
          {person.shortName}
        </span>
        {detail && (
          <span className="font-body text-body-sm text-light-on-surface-variant">{detail}</span>
        )}
      </span>
    </span>
  );
}
