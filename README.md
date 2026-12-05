# Mkey cho Linux (Rust)

Bộ gõ tiếng Việt kiểu **VNI**, bảng mã **Unicode**, chính tả kiểu mới (hoà, khoẻ,
thuỷ) cho Ubuntu GNOME chạy **Wayland**. Không dùng IBus hay Fcitx.

Đây là nhánh `feat/linux-rust`. Bản macOS (Telex / VNI) nằm ở nhánh
[`main`](https://github.com/mantrandev/Mkey/tree/main).

📖 **[Hướng dẫn đầy đủ](Sources/linux-rs/HUONG-DAN.md)** ·
[English summary](Sources/linux-rs/README.md)

## Tính năng

- Gõ VNI, `Ctrl+Space` bật/tắt, thanh trên cùng hiện **VI** / **EN**
- Tuỳ chọn bàn phím kiểu Mac: đảo Alt ↔ Ctrl, `Cmd+Tab`, `Cmd+Backspace`, phím
  tắt terminal (Ghostty, Ptyxis), chụp màn hình, lặp phím nhanh
- Tuỳ chọn F1–F12 là phím F thật trên bàn phím dùng driver `hid_apple`

## Cài đặt

Đã dùng trên Ubuntu 26.04.1 LTS, layout `us`. Hãy gỡ bộ gõ tiếng Việt khác trước
(xem [mục 1 của hướng dẫn](Sources/linux-rs/HUONG-DAN.md#1-cài-đặt)).

```bash
sudo apt install cargo git
```
```bash
git clone -b feat/linux-rust https://github.com/mantrandev/Mkey.git ~/Mkey
```
```bash
~/Mkey/Sources/linux-rs/install.sh
```

Tuỳ chọn, bàn phím kiểu Mac:

```bash
~/Mkey/Sources/linux-rs/gnome-mac.py
```

Tuỳ chọn, F1–F12 (cắm bàn phím trước khi chạy):

```bash
~/Mkey/Sources/linux-rs/fn-keys.sh
```

Sau đó **khởi động lại máy**.

## Lưu ý bảo mật

Mkey cần user nằm trong group `input`. Khi đó mọi chương trình chạy bằng user của
bạn đều đọc được phím gõ. Bàn phím gặp sự cố thì tắt Mkey:

```bash
systemctl --user disable --now mkey
```

## Giấy phép

[GPL-3.0](LICENSE). Fork từ [OpenKey](https://github.com/tuyenvm/OpenKey).
