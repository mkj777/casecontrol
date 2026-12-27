import { renderToString } from 'react-dom/server'
import { App } from './site/app'

export { DESCRIPTION, SITE, TITLE } from './product/domain/facts'
export { structuredData } from './product/domain/structured-data'
export const render = () => renderToString(<App />)
