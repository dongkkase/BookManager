import React from 'react';
import { createRoot } from 'react-dom/client';
import { SelectMenuLayer } from '../backup/legacy2/src/components/SelectMenuLayer.jsx';
import { initializeMotionPreference } from '../backup/legacy2/src/motionPolicy.js';
import '../backup/legacy2/src/styles/global.css';
import ViewerApp from '../backup/legacy2/src/ViewerApp.jsx';

initializeMotionPreference();
document.head.style.setProperty('display', 'none', 'important');
const url = new URL(location.href);
url.searchParams.set('viewer', '1');
url.searchParams.set('webViewer', '1');
history.replaceState(null, '', url);
createRoot(document.getElementById('root')).render(<>
    <SelectMenuLayer />
    <ViewerApp />
</>);
