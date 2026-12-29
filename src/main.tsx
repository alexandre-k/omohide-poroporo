import {createRoot} from 'react-dom/client';
import App from './App.tsx';
import { ReturnPage } from './login/ReturnPage.tsx';
import { findWayBack } from './login/wayBack.ts';
import { SharedPage } from './shared/SharedPage.tsx';
import './index.css';

const shareToken = new URLSearchParams(window.location.search).get('share');
const wayBack = findWayBack(window.location.href);

createRoot(document.getElementById('root')!).render(
  wayBack ? (
    <ReturnPage wayBack={wayBack} />
  ) : shareToken === null ? (
    <App />
  ) : (
    <SharedPage token={shareToken} />
  ),
);
