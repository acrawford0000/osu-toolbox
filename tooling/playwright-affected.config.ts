import { browserConfig } from '../playwright.config';
import { hostNames } from './browser-builds.mjs';

const requested = process.env.OSU_TOOLBOX_PREVIEW_HOSTS;
const selected = requested?.split(',').filter(Boolean);
if (selected?.some((app) => !hostNames.includes(app))) throw new Error('Unknown preview host.');

export default browserConfig(selected);
