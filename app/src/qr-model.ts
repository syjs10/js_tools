import QRCode from "qrcode";
import jsQR from "jsqr";
export interface QrOptions {
  width: number;
  margin: number;
  errorCorrectionLevel: "L" | "M" | "Q" | "H";
  foreground: string;
  background: string;
}
export const defaultQrOptions: QrOptions = {
  width: 512,
  margin: 4,
  errorCorrectionLevel: "M",
  foreground: "#172038",
  background: "#ffffff",
};
export function validateQrOptions(options: QrOptions) {
  if (
    !Number.isInteger(options.width) ||
    options.width < 128 ||
    options.width > 4096 ||
    !Number.isInteger(options.margin) ||
    options.margin < 4 ||
    options.margin > 16 ||
    !["L", "M", "Q", "H"].includes(options.errorCorrectionLevel) ||
    ![options.foreground, options.background].every((color) =>
      /^#[0-9a-f]{6}$/i.test(color),
    )
  )
    throw new Error("二维码图片选项无效。");
}
export async function generateQr(
  text: string,
  options = defaultQrOptions,
): Promise<string> {
  if (!text) throw new Error("请输入 URL 或二维码内容。");
  validateQrOptions(options);
  try {
    return await QRCode.toDataURL(text, {
      width: options.width,
      margin: options.margin,
      errorCorrectionLevel: options.errorCorrectionLevel,
      color: { dark: options.foreground, light: options.background },
    });
  } catch {
    throw new Error("内容超出二维码容量，请缩短文本或降低纠错级别。");
  }
}
export function decodeQrPixels(
  data: Uint8ClampedArray,
  width: number,
  height: number,
): string | null {
  if (data.length !== width * height * 4 || width <= 0 || height <= 0)
    throw new Error("二维码图片数据无效。");
  return (
    jsQR(data, width, height, { inversionAttempts: "attemptBoth" })?.data ??
    null
  );
}
export async function decodeQrImage(source: string): Promise<string | null> {
  const image = new Image();
  image.src = source;
  await image.decode();
  const canvas = document.createElement("canvas");
  canvas.width = image.naturalWidth;
  canvas.height = image.naturalHeight;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) throw new Error("无法读取图片。");
  ctx.drawImage(image, 0, 0);
  const pixels = ctx.getImageData(0, 0, canvas.width, canvas.height);
  return decodeQrPixels(pixels.data, pixels.width, pixels.height);
}
