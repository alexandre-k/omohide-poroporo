import {createRoot} from 'react-dom/client';
import App from './App.tsx';
import { SharedPage } from './shared/SharedPage.tsx';
import './index.css';

const shareToken = new URLSearchParams(window.location.search).get('share');

createRoot(document.getElementById('root')!).render(
  shareToken === null ? <App /> : <SharedPage token={shareToken} />,
);
