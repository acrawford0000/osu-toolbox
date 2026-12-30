import { browserConfig } from '../playwright.config';

const requested = process.env.OSU_TOOLBOX_PREVIEW_HOSTS;
const selected = requested === '' ? [] : requested?.split(',');

export default browserConfig(selected);
