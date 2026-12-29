import type {
  FamilyMember,
  MemberId,
  MomentItem,
  NotificationItem,
  SubscriberDevice,
} from '../types';

export const FAMILY_CODE = 'CHEN-2026';
export const FAMILY_NAME = 'チェン家';

export const IMAGES = {
  avatarMilo:
    'https://lh3.googleusercontent.com/aida/ALJJyrCs-4cF3QAWZ25PJeiff1UygFXLstF4SQp6yrTsMJlYn2TbJhmxOp7PSMh1EpAMHWy77sItADo3YZVvash2KtiJCt9Hfv48ddEipgCUqvwAblKtG2a8NxadZwyM6qjqq2e7eBi_Z1jBQdkpxorCKpgYmVMAdiP14VCWQkZkS7sjAHEBCehHoLnzKuyBigC5smZtQd_sHe5TvuChuiVS0SPdg3fi_5DNgyUm_7FlMC-NEJCnGvY',
  avatarMaya:
    'https://lh3.googleusercontent.com/aida/ALJJyrBIYLw4q9zRJCSJvzFYro1hIblS7a-wpFRzHkbgt0FIuq06BBca6PgKUufvp5TwGomb8DSykrAV0XjfUjAfPrCAcDwUTJasRCoaUa3s51Uj1a8Wk4nlolryEG2euP6Z7CCdlh4Ga1on37aHRBB-o01ho-SOPisRJcwTe1p2jCEga-fKRO4uwV1Rq2nynVuO4vUM2GrezmjdmhuxkS8rIjPpnYvnadg_mq9Cpx2McXVjqRieD3c',
  avatarLeo:
    'https://lh3.googleusercontent.com/aida/ALJJyrAL-l7b-zCh_aSwrDaytRluJ_fJWyFFO4u6DGBQBHko7Svnv1VOxbPRzsxjYXxvHa206OKDyXcFiGtRa7ZaYOAwXG2jRSt5a87_4M8hyDfkSpg4DqeL8hAwIB5BEn01ZiKfHSwyP9ULmNUcHBvW8_p5FlwNEFliybnDVMZnEcS86pA-mTI_3x6rK5n5G-i-u9mcR4sJ6nuUd7weLcVa3wv7mm1A6LmuqMz2Ih_nO_VRzo9mEQ',
  avatarLin:
    'https://lh3.googleusercontent.com/aida/ALJJyrCzy0yfpyuQtxKqN45PmkdtTEOyynl354KgJ9jFS5kLLvWU0U7O8ev6WWj-hLq0pe3J1Uq-Y9d85_DPGsRFOx6v8sX_C5HmXSu3SmUAEUtPnjUoRIHe-eHvwf4i8J6tjE9MByDAcnQQcp38iBpFoEXTwETwWXmRggwo8j0NWGdYMJmlXdLkXRZJOznLpLj5uVWZyjuGmeLMcfl1JzBDZaxBpngOltYsy8-Df2xMzu8yHhXhCA',
  momentMiloTummy:
    'https://lh3.googleusercontent.com/aida/ALJJyrDuXqmzrsmOu2dTMYrYEoOVMmxHzo3sE2LOr_E7849HQiOIZOGqQ_Gw9YkWTdw_ndGtB7xyDKRTjUnOMo0S9qutC9WKDZWohmjFPVxzZoW56Jx_f8GWRSO-lZTaAtz9fL5VcTNZTSQYUg9e6CeAR5KYXEMTxiWzyuzxtLkk5NwF-sqGwIuslrhIqGvs-LAXxSPXjnvyTtLKXQWfFvQj0BwhNBLX9Fb5N_aHHfWj4jzQ-UEsRG0eSC9QjJw',
  momentMiloCrib:
    'https://lh3.googleusercontent.com/aida/ALJJyrAd-l5wlcL4J6UqwC1BJObhGSlQfzzoy_iDOGtvl_xpUB_qbgWhZoM3XCv0E_-dal2cUJtnNgii36gEl2damUDsTtsXqoC-_Z_2V0Idac2RDwaDdVX6GxaBfqO_RVH5FIDBUBdepC91Zfv2zmcVMb9pJTViyBHmuKclQ3pK0Bnpfb6z2q5MrDc4fBlRcH4pkbvBuuFN9JXGsCQZ62-2RBn5lxwFygvAedXW8DkvjgmA0jHaTS90PbQ2FXc',
  momentFamilyPorch:
    'https://lh3.googleusercontent.com/aida/ALJJyrDOnHiJ_2hElWsYPVYmHeHe3jTnwm30sDRnq4WHPMjyVd2-zpMHMKumhLU7zOjAj24lrjpgGbeklWdvzManpbMQtrZfoJNJ3Q9GnZyX_UMgDAMHY4pfqtTvBrvvN3ZSEmwhff22I2GVutZirYdLyFhRku3doWVWLqcjEvxcb7tUGyeyq0s4X6MFfdJDGlkoG1GOK6RPAYhhFh0p83tAaAbxhg739bOqA7W2v_3oIJTnaCiO4pgU334UAIRQiVY',
} as const;

export const FAMILY_MEMBERS: FamilyMember[] = [
  {
    id: 'milo',
    shortName: 'ミロ',
    fullName: 'ミロ・チェン',
    email: 'milo@chen.family',
    avatar: IMAGES.avatarMilo,
    coverImage: IMAGES.momentMiloTummy,
    albumLink: 'https://omohide.family/chen/milo',
    basePhotoCount: 128,
    baseVideoCount: 14,
    canLogin: false,
  },
  {
    id: 'maya',
    shortName: 'マヤ',
    fullName: 'マヤ・チェン',
    email: 'maya@chen.family',
    avatar: IMAGES.avatarMaya,
    coverImage: IMAGES.avatarMaya,
    albumLink: 'https://omohide.family/chen/maya',
    basePhotoCount: 84,
    baseVideoCount: 6,
    canLogin: true,
  },
  {
    id: 'leo',
    shortName: 'レオ',
    fullName: 'レオ・チェン',
    email: 'leo@chen.family',
    avatar: IMAGES.avatarLeo,
    coverImage: IMAGES.avatarLeo,
    albumLink: 'https://omohide.family/chen/leo',
    basePhotoCount: 76,
    baseVideoCount: 9,
    canLogin: true,
  },
  {
    id: 'lin',
    shortName: 'おばあちゃん',
    fullName: 'リンおばあちゃん',
    email: 'lin@chen.family',
    avatar: IMAGES.avatarLin,
    coverImage: IMAGES.momentFamilyPorch,
    albumLink: 'https://omohide.family/chen/lin',
    basePhotoCount: 62,
    baseVideoCount: 4,
    canLogin: true,
  },
];

export const MEMBER_MAP: Record<MemberId, FamilyMember> = FAMILY_MEMBERS.reduce(
  (acc, member) => {
    acc[member.id] = member;
    return acc;
  },
  {} as Record<MemberId, FamilyMember>,
);

export const INITIAL_MOMENTS: MomentItem[] = [
  {
    id: 'm1',
    dayGroup: '今日',
    daySubtitle: '12月28日',
    time: '14:14',
    fullDateLabel: '今日 · 14:14',
    shortDate: '12月28日',
    authorId: 'leo',
    authorName: 'レオ・チェン',
    authorAvatar: IMAGES.avatarLeo,
    people: ['milo', 'leo'],
    type: 'video',
    duration: '0:24',
    title: '朝のうつぶせ遊び',
    caption: 'リビングの窓辺で朝のうつぶせ遊び — はじめての声を出しての大笑い！',
    imageUrl: IMAGES.momentMiloTummy,
    shareLink: 'https://omohide.family/chen/m/dec28-tummy',
    createdAt: 1766959640000,
  },
  {
    id: 'm2',
    dayGroup: '今日',
    daySubtitle: '12月28日',
    time: '11:30',
    fullDateLabel: '今日 · 11:30',
    shortDate: '12月28日',
    authorId: 'maya',
    authorName: 'マヤ・チェン',
    authorAvatar: IMAGES.avatarMaya,
    people: ['milo', 'maya', 'lin'],
    type: 'photo',
    title: 'お昼寝のミロ',
    caption: 'おばあちゃんがそばで読書する中、木のバシネットでぐっすりお昼寝。',
    imageUrl: IMAGES.momentMiloCrib,
    shareLink: 'https://omohide.family/chen/m/dec28-nap',
    createdAt: 1766949800000,
  },
  {
    id: 'm3',
    dayGroup: '昨日',
    daySubtitle: '12月27日',
    time: '16:45',
    fullDateLabel: '昨日 · 16:45',
    shortDate: '12月27日',
    authorId: 'lin',
    authorName: 'リンおばあちゃん',
    authorAvatar: IMAGES.avatarLin,
    people: ['maya', 'leo', 'lin'],
    type: 'photo',
    title: '日当たりの良い縁側で点心',
    caption: '夕方冷えてくる前に、日当たりの良い縁側でお茶と蒸し餃子。',
    imageUrl: IMAGES.momentFamilyPorch,
    shareLink: 'https://omohide.family/chen/m/dec27-porch',
    createdAt: 1766882700000,
  },
  {
    id: 'm4',
    dayGroup: '12月25日',
    daySubtitle: '12月25日',
    time: '09:15',
    fullDateLabel: '12月25日 · 09:15',
    shortDate: '12月25日',
    authorId: 'maya',
    authorName: 'マヤ・チェン',
    authorAvatar: IMAGES.avatarMaya,
    people: ['milo'],
    type: 'photo',
    title: '笑顔のポートレート',
    caption: 'クリスマスの朝のにっこり笑顔。',
    imageUrl: IMAGES.avatarMilo,
    shareLink: 'https://omohide.family/chen/m/dec25-smile',
    createdAt: 1766682900000,
  },
];

export const INITIAL_NOTIFICATIONS: NotificationItem[] = [
  {
    id: 'n1',
    momentId: 'm1',
    authorName: 'レオ・チェン',
    authorAvatar: IMAGES.avatarLeo,
    targetLabel: 'ミロ',
    mediaLabel: '動画（0:24）',
    timestampLabel: '今日 · 14:14',
    thumbnailUrl: IMAGES.momentMiloTummy,
    unread: true,
  },
  {
    id: 'n2',
    momentId: 'm2',
    authorName: 'マヤ・チェン',
    authorAvatar: IMAGES.avatarMaya,
    targetLabel: 'ミロとおばあちゃん',
    mediaLabel: '写真',
    timestampLabel: '今日 · 11:30',
    thumbnailUrl: IMAGES.momentMiloCrib,
    unread: false,
  },
  {
    id: 'n3',
    momentId: 'm3',
    authorName: 'リンおばあちゃん',
    authorAvatar: IMAGES.avatarLin,
    targetLabel: 'マヤとレオ',
    mediaLabel: '写真',
    timestampLabel: '昨日 · 16:45',
    thumbnailUrl: IMAGES.momentFamilyPorch,
    unread: false,
  },
];

export const INITIAL_SUBSCRIBERS: SubscriberDevice[] = [
  {
    id: 'sub-maya',
    name: 'マヤ・チェン',
    roleLabel: 'オーナー · 即時ポップアップ',
    avatar: IMAGES.avatarMaya,
    enabled: true,
  },
  {
    id: 'sub-leo',
    name: 'レオ・チェン',
    roleLabel: 'メンバー · 即時ポップアップ',
    avatar: IMAGES.avatarLeo,
    enabled: true,
  },
  {
    id: 'sub-lin',
    name: 'リンおばあちゃん',
    roleLabel: 'メンバー · 即時ポップアップ',
    avatar: IMAGES.avatarLin,
    enabled: true,
  },
  {
    id: 'sub-milo-frame',
    name: 'ミロのタブレット',
    roleLabel: 'フォトフレーム · 自動同期',
    avatar: IMAGES.avatarMilo,
    enabled: true,
  },
];

export const UPLOAD_PRESET_MEDIA: Array<{
  id: string;
  src: string;
  alt: string;
  type: 'photo' | 'video';
  duration?: string;
}> = [
  {
    id: 'preset-1',
    src: IMAGES.momentMiloTummy,
    alt: '動画クリップ1',
    type: 'video',
    duration: '0:18',
  },
  {
    id: 'preset-2',
    src: IMAGES.momentMiloCrib,
    alt: '写真2',
    type: 'photo',
  },
  {
    id: 'preset-3',
    src: IMAGES.momentFamilyPorch,
    alt: '写真3',
    type: 'photo',
  },
];

export function formatDurationSeconds(totalSeconds: number): string {
  const safe = Math.max(0, Math.floor(totalSeconds));
  const mins = Math.floor(safe / 60);
  const secs = safe % 60;
  return `${mins}:${secs < 10 ? '0' : ''}${secs}`;
}

export function parseDurationToSeconds(duration?: string): number {
  if (!duration) return 14;
  const parts = duration.split(':').map((n) => Number.parseInt(n, 10));
  if (parts.length === 2 && Number.isFinite(parts[0]) && Number.isFinite(parts[1])) {
    return Math.max(1, parts[0] * 60 + parts[1]);
  }
  return 14;
}

export function getMemberCounts(member: FamilyMember, moments: MomentItem[]) {
  const extraMoments = moments.filter((m) => !['m1', 'm2', 'm3', 'm4'].includes(m.id));
  const addedPhotos = extraMoments.filter(
    (m) => m.type === 'photo' && m.people.includes(member.id),
  ).length;
  const addedVideos = extraMoments.filter(
    (m) => m.type === 'video' && m.people.includes(member.id),
  ).length;
  return {
    photos: member.basePhotoCount + addedPhotos,
    videos: member.baseVideoCount + addedVideos,
  };
}
