declare module 'simple-mind-map' { export default class MindMap { static usePlugin(plugin:any):typeof MindMap; constructor(options:any); [key:string]:any } }
declare module 'simple-mind-map/src/plugins/*.js' { const plugin:any; export default plugin; }
