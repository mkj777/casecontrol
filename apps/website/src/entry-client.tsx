import './styles.css'
import { hydrateRoot } from 'react-dom/client'
import { App } from './site/app'

const root = document.getElementById('root')
if (root) hydrateRoot(root, <App />)
