# Mkey Linux (Rust) – hướng dẫn

Bộ gõ tiếng Việt kiểu **VNI**, bảng mã **Unicode**, chính tả kiểu mới (hoà, khoẻ,
thuỷ) cho Ubuntu GNOME chạy **Wayland**. Không dùng IBus hay Fcitx.

Đã dùng trên Ubuntu 26.04.1 LTS, layout `us`.

## 1. Cài đặt

Gỡ bộ gõ khác trước, nếu không hai bộ gõ sẽ cùng bỏ dấu:

```bash
sudo apt purge --no-auto-remove 'ibus*' 'fcitx5*'
```
```bash
im-config -n none
```

Xem kỹ danh sách apt sẽ gỡ trước khi đồng ý. Chưa nên chạy `apt autoremove`.

Cài Mkey:

```bash
sudo apt install cargo git
```
```bash
git clone -b feat/linux-rust https://github.com/mantrandev/Mkey.git ~/Mkey
```
```bash
~/Mkey/Sources/linux-rs/install.sh
```

Tuỳ chọn, bàn phím kiểu Mac (xem mục 4):

```bash
~/Mkey/Sources/linux-rs/gnome-mac.py
```

**Khởi động lại máy.** Đăng xuất rồi đăng nhập có thể chưa đủ để nhận group
`input`.

## 2. Gõ VNI

| Phím | Tác dụng | Ví dụ |
|---|---|---|
| `1` `2` `3` `4` `5` | sắc, huyền, hỏi, ngã, nặng | `ma1` → má |
| `0` | bỏ dấu thanh | `ma10` → ma |
| `6` | mũ (â, ê, ô) | `vie6t5` → việt |
| `7` | móc (ơ, ư) | `nguoi72` → người |
| `8` | trăng (ă) | `na8m` → năm |
| `9` | gạch (đ) | `d9i` → đi |

- Gõ lại cùng một số để bỏ dấu: `man11` → `man1`.
- Khi trong từ đã có chữ số thường, các phím sau giữ nguyên tới hết từ:
  `man113` → `man13`.
- Từ kết thúc khi gõ dấu cách, dấu câu, Enter, phím mũi tên, khi bấm chuột,
  hoặc khi giữ một phím tới lúc nó bắt đầu lặp.
- Chỉ hàng số phía trên bỏ dấu được. Bàn phím số bên phải gõ ra số.

## 3. Bật/tắt và biểu tượng

- `Ctrl+Space` bật/tắt tiếng Việt. Lệnh `mkey toggle` cũng vậy
  (`~/.local/bin/mkey toggle`).
- Thanh trên cùng hiện **VI**, **EN**, hoặc `--` khi Mkey không chạy. Menu của
  biểu tượng cũng bật/tắt được.
- Mkey chạy nền nên không có trên dock.

**Nhớ chuyển sang EN khi gõ mật khẩu có chữ số.** Mkey không biết ô nào là ô mật
khẩu, kể cả dấu nhắc `sudo` trong terminal.

## 4. Bàn phím kiểu Mac

`gnome-mac.py` đặt:

| Cài đặt | Giá trị |
|---|---|
| Đảo Alt ↔ Ctrl (hai bên) | phím cạnh Space (Cmd) làm việc của Ctrl |
| Chuyển ứng dụng | thêm `Cmd+Tab` |
| Chụp màn hình | `Cmd+Shift+3` cả màn hình; `Cmd+Shift+4` / `5` mở công cụ chụp, chọn vùng rồi Enter |
| Lặp phím | chờ 225 ms, lặp mỗi 30 ms |
| Terminal | phím tắt kiểu Mac cho Ghostty và Ptyxis (bảng bên dưới) |

Mkey tự nhận ra kiểu đảo này:

| Phím | Tác dụng |
|---|---|
| `Cmd+Backspace` | xoá về đầu dòng |
| `Cmd+Delete` | xoá về cuối dòng |
| `Ctrl+Space` (phím có chữ Ctrl) | bật/tắt tiếng Việt |

`Super+Backspace` và `Super+Delete` cũng xoá dòng, kể cả khi không đảo.

### Hàng phím F1–F12

Bàn phím mang mã USB của Apple (ở máy này là `2.4G Dongle`, `05ac:024f`) được
driver `hid_apple` điều khiển, nên hàng F mặc định ra âm lượng, độ sáng như trên
Mac. Để F1–F12 là phím F thật (hotkey trong game), cắm bàn phím rồi chạy:

```bash
~/Mkey/Sources/linux-rs/fn-keys.sh
```

Phím âm lượng chuyển sang `Fn` + phím F. Cài đặt có hiệu lực ngay và còn sau khi
khởi động lại. Quay lại như cũ:

```bash
~/Mkey/Sources/linux-rs/fn-keys.sh --undo
```

Kiểm tra: `cat /sys/module/hid_apple/parameters/fnmode` ra `2`.

### Terminal

| Phím | Ghostty | Ptyxis |
|---|---|---|
| `Cmd+C` | copy; không bôi chọn thì ngắt lệnh | như Ghostty, nhưng còn bôi chọn thì vẫn là copy |
| `Cmd+V`, `Cmd+A` | dán, chọn tất cả | như Ghostty |
| `Cmd+K` | xoá màn hình | xoá màn hình và lịch sử cuộn |
| `Cmd+T` `Cmd+N` `Cmd+W` `Cmd+Q` | tab mới, cửa sổ mới, đóng, thoát | như Ghostty |
| `Cmd+F`, `Cmd+1`…`8` | tìm, chuyển tab | như Ghostty |
| `Ctrl+C`, `Ctrl+D`, `Ctrl+R`… | gửi ký tự điều khiển như Mac | **không được**; dùng `Cmd+D`, `Cmd+R`… |
| `Cmd+Backspace` / `Cmd+Delete` | xoá về đầu / cuối dòng | **không được**; dùng `Cmd+U` |

Cấu hình Ghostty nằm trong `~/.config/ghostty/mkey-mac.conf` (bản gốc:
`ghostty-mac.conf`), được nạp bằng một dòng `config-file` thêm vào config của
bạn. Mở cửa sổ Ghostty mới hoặc nạp lại config để áp dụng.

### Khác với Mac

- Chuyển tab trình duyệt bằng `Cmd+PageUp` / `Cmd+PageDown`.
- Thời gian chờ 225 ms khá ngắn. Nếu hay bị ra chữ đôi:

  ```bash
  gsettings set org.gnome.desktop.peripherals.keyboard delay 300
  ```

  rồi `systemctl --user restart mkey`.

Bỏ kiểu Mac (tốc độ lặp phím về mặc định GNOME), sau đó khởi động lại:

```bash
~/Mkey/Sources/linux-rs/gnome-mac.py --undo
```

Mkey đọc kiểu đảo phím và thời gian chờ lúc khởi động. Nếu đổi chúng bằng tay,
chạy `systemctl --user restart mkey`.

## 5. Khi có lỗi

Bàn phím bị kẹt (dán lệnh bằng chuột):

```bash
systemctl --user disable --now mkey
```

| Hiện tượng | Kiểm tra |
|---|---|
| Gõ ra nguyên chữ số | biểu tượng đang `EN` hoặc `--` |
| `no readable input device` trong log | `id -nG` phải có `input`; khởi động lại máy |
| Mất chữ có dấu hoặc ra ký tự lạ | `gsettings get org.gnome.desktop.input-sources xkb-options` phải có `mkey:vni`; khởi động lại máy |
| Chỉ một ứng dụng bị sai | ghi lại tên app, phím đã gõ, chữ hiện ra |

Xem log:

```bash
journalctl --user -u mkey -u mkey-indicator -b --no-pager
```

## 6. Cập nhật

```bash
git -C ~/Mkey pull
```
```bash
~/Mkey/Sources/linux-rs/install.sh
```
```bash
systemctl --user restart mkey mkey-indicator
```

Nếu bản mới đổi bảng phím XKB thì khởi động lại máy.

## 7. Gỡ cài đặt

```bash
~/Mkey/Sources/linux-rs/gnome-mac.py --undo
```
```bash
systemctl --user disable --now mkey mkey-indicator
```
```bash
rm -r ~/.local/bin/mkey ~/.local/share/mkey ~/.config/systemd/user/mkey.service ~/.config/systemd/user/mkey-indicator.service ~/.config/xkb/symbols/mkey ~/.config/xkb/rules/evdev
```
```bash
sudo rm /etc/udev/rules.d/99-mkey-uinput.rules /etc/modules-load.d/uinput.conf
```
```bash
sudo gpasswd -d $USER input
```

Nếu đã chạy `fn-keys.sh`:

```bash
~/Mkey/Sources/linux-rs/fn-keys.sh --undo
```

Cuối cùng bỏ `mkey:vni` khỏi `xkb-options` (nếu không còn tuỳ chọn nào khác):

```bash
gsettings reset org.gnome.desktop.input-sources xkb-options
```

## 8. Cách hoạt động

```
bàn phím thật ──evdev (grab)──▶ mkey ──uinput──▶ "Mkey Virtual Keyboard" ──▶ GNOME
chuột ─────────evdev (chỉ đọc)─▶ bấm chuột = kết thúc từ
```

| File | Nội dung |
|---|---|
| `src/engine.rs` | bộ ghép VNI: lưu phím thô của từ, ghép lại sau mỗi phím rồi so với chữ đang hiện để ra số Backspace và chuỗi cần gõ |
| `src/keymap.rs` | bảng mã phím, sinh file XKB |
| `src/main.rs` | daemon: đọc thiết bị, gõ phím, phím tắt, `mkey toggle` |
| `indicator.py` | biểu tượng VI/EN (StatusNotifierItem) |
| `install.sh` | build, cài, cấp quyền, tạo service |
| `gnome-mac.py` | cấu hình GNOME và terminal kiểu Mac |
| `fn-keys.sh` | F1–F12 là phím F trên bàn phím dùng `hid_apple` |
| `ghostty-mac.conf` | phím tắt Ghostty |

uinput chỉ gửi được mã phím, nên 67 chữ tiếng Việt được gán vào 34 mã phím trống
qua tuỳ chọn XKB `mkey:vni` (mỗi phím 4 tầng, tầng 3 và 4 dùng `<LVL3>`).

### Những điều đã vấp phải

- **Mã phím phải được Chromium biết.** Chromium (Brave, ứng dụng Electron) lặng
  lẽ bỏ mã lạ như 130, 151, 218, trong khi GTK vẫn nhận. Đổi bảng `SPARE` thì
  phải thử cả trong Brave.
- **Mã phím phải dưới 256 (XKB)** để ứng dụng XWayland nhận được.
- **Bỏ qua lặp phím của kernel** (250 ms). Ứng dụng lặp theo thời gian chờ của
  GNOME.
- **Không mở lại mọi thiết bị khi quét.** Đóng một node evdev mất khoảng 10 ms;
  quét 21 thiết bị từng làm đứng 200 ms mỗi 3 giây.
- **GNOME không nạp lại XKB ngay** khi file hay tuỳ chọn đổi. Khởi động lại,
  hoặc đổi layout sang cái khác rồi đổi về.
- **Thả Super một mình sẽ mở Overview**, nên khi xoá dòng Mkey chèn thêm một
  phím trước khi thả.

### Phát triển

```bash
cd ~/Mkey/Sources/linux-rs && cargo test
```

Unit test kiểm bộ ghép VNI và logic daemon với một màn hình giả. Chúng không
kiểm được ứng dụng có nhận phím hay không; việc đó phải gõ thử thật.

## 9. Giới hạn và bảo mật

- Chỉ hỗ trợ GNOME trên Wayland với layout `us`. Không có Telex, macro hay bảng
  mã khác.
- Thành viên group `input` đọc được mọi phím bấm, nên mọi chương trình chạy dưới
  user của bạn cũng vậy.
- Trạng thái CapsLock do Mkey tự theo dõi; đổi chức năng phím CapsLock sẽ làm
  lệch. Đèn CapsLock có thể không đúng.
- Thiết bị vừa là bàn phím vừa là con trỏ trên cùng một node không được Mkey
  nhận.
