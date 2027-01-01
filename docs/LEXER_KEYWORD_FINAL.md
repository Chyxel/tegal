# Kamus Keyword Lexer Tegal (`lib.rs`)

Pemetaan 1-ke-1 dari 54 keyword bahasa Inggris di `keyword_kind()` ke Bahasa Tegalan-Ngapak (1 kata).

## 1. Struktur File & OOP

| `TokenKind`  | Saat Ini (`lib.rs`) | Tegalan-Ngapak | Catatan                   |
| :----------- | :------------------ | :------------- | :------------------------ |
| `Package`    | `package`           | `paket`        | Deklarasi namespace/paket |
| `Import`     | `import`            | `impor`        | Impor modul/simbol        |
| `Class`      | `class`             | `wadah`        | Definisi kelas OOP        |
| `Interface`  | `interface`         | `aturan`       | Kontrak metode            |
| `Struct`     | `struct`            | `wangun`       | Value type / struct data  |
| `Enum`       | `enum`              | `pilihan`      | Tipe enumerasi            |
| `Extends`    | `extends`           | `nurun`        | Pewarisan                 |
| `Implements` | `implements`        | `manut`        | Implementasi `aturan`     |

## 2. Visibility & Modifier

| `TokenKind` | Saat Ini (`lib.rs`) | Tegalan-Ngapak | Catatan                       |
| :---------- | :------------------ | :------------- | :---------------------------- |
| `Public`    | `public`            | `umum`         | Akses terbuka                 |
| `Private`   | `private`           | `dewekan`      | Akses internal                |
| `Protected` | `protected`         | `dijaga`       | Akses paket & turunan         |
| `Static`    | `static`            | `tetep`        | Milik tipe/wadah              |
| `Final`     | `final`             | `mentok`       | Tidak bisa diubah/di-override |
| `Abstract`  | `abstract`          | `bayangan`     | Kerangka / belum konkret      |

## 3. Tipe Data Primitif & Inferensi

| `TokenKind` | Saat Ini (`lib.rs`) | Tegalan-Ngapak | Catatan                           |
| :---------- | :------------------ | :------------- | :-------------------------------- |
| `Void`      | `void`              | `kosong`       | Tidak mengembalikan nilai         |
| `Boolean`   | `boolean`           | `logika`       | Nilai `bener` / `belih`           |
| `Byte`      | `byte`              | `cilik`        | Signed 8-bit                      |
| `Short`     | `short`             | `pendek`       | Signed 16-bit                     |
| `Int`       | `int`               | `angka`        | Signed 32-bit                     |
| `Long`      | `long`              | `dawa`         | Signed 64-bit                     |
| `U8`        | `u8`                | `u8`           | Tetap teknis agar ringkas & jelas |
| `U16`       | `u16`               | `u16`          | Tetap teknis agar ringkas & jelas |
| `U32`       | `u32`               | `u32`          | Tetap teknis agar ringkas & jelas |
| `U64`       | `u64`               | `u64`          | Tetap teknis agar ringkas & jelas |
| `Isize`     | `isize`             | `isize`        | Pointer-sized signed int          |
| `Usize`     | `usize`             | `usize`        | Pointer-sized unsigned int        |
| `Float`     | `float`             | `pecah`        | Desimal 32-bit                    |
| `Double`    | `double`            | `pecahan`      | Desimal 64-bit                    |
| `Char`      | `char`              | `aksara`       | Satu karakter                     |
| `Var`       | `var`               | `otomatis`     | Inferensi tipe lokal              |

## 4. Kontrol Alur & Perulangan

| `TokenKind` | Saat Ini (`lib.rs`) | Tegalan-Ngapak | Catatan                   |
| :---------- | :------------------ | :------------- | :------------------------ |
| `Return`    | `return`            | `balikna`      | Mengembalikan nilai       |
| `If`        | `if`                | `angger`       | Percabangan awal          |
| `Else`      | `else`              | `liyane`       | Percabangan alternatif    |
| `While`     | `while`             | `selagine`     | Perulangan cek awal       |
| `For`       | `for`               | `baleni`       | Perulangan                |
| `Do`        | `do`                | `lakoni`       | Perulangan cek akhir      |
| `Break`     | `break`             | `pedhot`       | Hentikan loop             |
| `Continue`  | `continue`          | `liwat`        | Lanjut iterasi berikutnya |

## 5. Literal & Referensi Objek

| `TokenKind` | Saat Ini (`lib.rs`) | Tegalan-Ngapak | Catatan              |
| :---------- | :------------------ | :------------- | :------------------- |
| `True`      | `true`              | `bener`        | Literal benar        |
| `False`     | `false`             | `belih`        | Literal salah        |
| `Null`      | `null`              | `laka`         | Referensi kosong     |
| `New`       | `new`               | `anyar`        | Konstruksi / alokasi |
| `This`      | `this`              | `kiye`         | Objek saat ini       |
| `Super`     | `super`             | `mbah`         | Referensi induk      |

## 6. Ownership, Memori & Safety

| `TokenKind` | Saat Ini (`lib.rs`) | Tegalan-Ngapak     | Catatan                                                            |
| :---------- | :------------------ | :----------------- | :----------------------------------------------------------------- |
| `Move`      | `move`              | `pindhah`          | Pindah ownership                                                   |
| `As`        | `as`                | `dadi`             | Cast eksplisit dan konversi tipe (ADR 0024)                        |
| `Borrow`    | `borrow`            | `nyilih`           | Pinjam referensi                                                   |
| `Mut`       | `mut`               | `owah`             | Dapat diubah (`mutable`)                                           |
| `Shared`    | `shared`            | `bareng`           | Referensi bersama                                                  |
| `Weak`      | `weak`              | `ringkih`          | Referensi lemah                                                    |
| `Stack`     | `stack`             | `tumpuk`           | Alokasi stack                                                      |
| `Heap`      | `heap`              | `wadhah` / `nggon` | Alokasi heap _(hindari `wadah` agar tidak bentrok dengan `class`)_ |
| `Inline`    | `inline`            | `gandheng`         | Hint inlining                                                      |
| `Unsafe`    | `unsafe`            | `nekat`            | Blok/fungsi tanpa cek keamanan standar                             |
