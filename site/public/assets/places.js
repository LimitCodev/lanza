// The folders of the invented machine, as a person writes them.
import { HOME, NVM } from './lookup.js';
const SHORT = NVM.replace(HOME, '~').replace(/versions.*bin/, '…/bin');
export const short = (text) => text.replaceAll(NVM, SHORT).replaceAll(HOME, '~');
export const full = (path) => path.replace('~', HOME);
