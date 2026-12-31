// TS 7 (TS2882) requires even side-effect imports of non-TS files to resolve.
declare module "*.css";
declare module "*.svg" {
  const url: string;
  export default url;
}
declare module "*.webp" {
  const url: string;
  export default url;
}
declare module "*.glb" {
  const url: string;
  export default url;
}
declare module "*.png" {
  const url: string;
  export default url;
}
declare module "*.jpg" {
  const url: string;
  export default url;
}
// For imports `with { type: "file" }`, see ItemIcon.tsx.
declare module "*.json" {
  const url: string;
  export default url;
}
