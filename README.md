# Lumo 0.2.0

Lokalne przesyłanie plików między komputerem i Androidem. Klient na PC jest napisany w Ruście z interfejsem egui i rendererem OpenGL. Aplikacja Android korzysta z Javy, systemowego wyboru dokumentów, MediaStore i lokalnego dekodera QR ZXing. Instrukcja użytkownika znajduje się w [START.txt](START.txt).

![Lumo na Linuksie z archiwum folderu w kolejce](docs/desktop.png)

## Co nowego w 0.2.0

- **Całe foldery.** Na komputerze przeciągnij katalog do okna lub użyj przycisku „Folder”. Na telefonie wybierz „Wyślij folder jako ZIP”. Archiwum zawiera katalog nadrzędny, pliki i puste podkatalogi. Zapisujesz jeden ZIP i sam decydujesz, gdzie go rozpakować.
- **Wznawianie w obie strony.** Po utracie połączenia zostaw obie aplikacje otwarte. Zeskanuj aktualny QR na tym samym komputerze i wybierz „Wznów wysyłkę” lub „Wznów odbiór” na telefonie. Lumo odczytuje zapisany fragment lokalnie, przesyła tylko dalsze bajty, a na końcu sprawdza cały plik.
- **Przerwane zapisy.** Gdy chcesz zrezygnować, użyj „Usuń przerwany zapis” na PC lub „Usuń fragment z telefonu” na Androidzie. Zakończenie aplikacji, zmiana interfejsu na komputerze lub rozpoczęcie następnego transferu w tym samym kierunku może uniemożliwić wznowienie. Wznawiany jest jeden plik w każdym kierunku. Pozostałe pliki z przerwanej serii wybierz ponownie.

Zaktualizuj aplikację na obu urządzeniach. Starszy klient Androida nie rozpoznaje QR drugiej wersji. Nowszy klient odczytuje też QR w wersji pierwszej, bez możliwości wznowienia.

## Uruchamianie i kompilacja

Desktop wymaga Rust 1.90 lub nowszego i Cargo. Wersja dla Linuksa korzysta z X11 lub Waylanda, OpenGL i systemowego portalu wyboru plików. KDE Plasma zwykle udostępnia go przez xdg-desktop-portal-kde.

```sh
cargo build --release --locked
cargo run --release --locked
```

W systemie Windows zainstaluj Rust z narzędziami kompilatora MSVC i użyj tej samej komendy. Wydanie Windows w archiwum zostało zbudowane na Linuksie z MinGW-w64. Ten wariant dodaje też ikonę do zasobów EXE. Wymaga x86_64-w64-mingw32-gcc i x86_64-w64-mingw32-windres w PATH.

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --release --locked --target x86_64-pc-windows-gnu
```

Android wymaga powłoki Bash, JDK 21, Android SDK Platform 35, Build Tools 35.0.0, curl, zip i sha256sum. Ustaw ANDROID_HOME na katalog SDK lub podaj bezpośrednio BUILD_TOOLS i ANDROID_JAR. Skrypt pobiera ZXing Core 3.5.3 z Maven Central i weryfikuje sumę. Nie wymaga Gradle. Wynik trafia do android/build/Lumo.apk.

```sh
bash android/build.sh
```

Domyślnie tworzony jest lokalny klucz testowy. Do wydania ze stałym podpisem podaj LUMO_KEYSTORE ze ścieżką do własnego magazynu z pojedynczym kluczem oraz LUMO_PASSWORD w środowisku. Nie zapisuj kluczy w repozytorium. Klucz załączonej wersji testowej nie jest częścią źródeł.

## Mechanizm transferu

- PC nasłuchuje na wybranym prywatnym albo link-local adresie IPv4. Telefon inicjuje połączenie TLS. W trybie USB używana jest karta sieciowa utworzona przez tethering na Androidzie. Tryb USB nasłuchuje na nowym lub wybranym adresie. Przy kilku kartach sprawdź adres ręcznie.
- QR niesie adres, port, skrót SHA-256 certyfikatu serwera i 24 losowe bajty jednorazowej autoryzacji. Telefon weryfikuje certyfikat przed wysłaniem tokenu. Token wygasa po pięciu minutach, jest zużywany przy połączeniu i zmienia się po rozłączeniu. Skanujący uzyskuje dostęp do kolejki oraz prawo zapisu w wybranym folderze. Nie pokazuj kodu osobom postronnym.
- Sesja używa własnego prostego protokołu binarnego w TLS. Wielobajtowe liczby są w kolejności sieciowej. Nazwa ma dwubajtową długość i dane UTF-8. Operacje L, G, P oraz Q odczytują kolejkę, pobierają plik po identyfikatorze, wysyłają plik i zamykają sesję.
- W wersji drugiej operacja U wysyła losowy 24-bajtowy identyfikator transferu wraz z rozmiarem i nazwą. Serwer odsyła offset wyłącznie po dopasowaniu identyfikatora, nazwy, rozmiaru i miejsca docelowego. Operacja D pobiera plik z kolejki po ID, od wskazanego offsetu. W obu kierunkach skrót obejmuje też dotychczasowe bajty.
- Dane płyną strumieniowo. Odbiorca sprawdza długość i SHA-256 przed publikacją. Na PC plik tymczasowy powstaje w folderze docelowym, a kolizje nazw dostają sufiks liczbowy. Android używa MediaStore.Downloads z IS_PENDING i potwierdza odbiór po zapisie.
- Historia pozostaje w pamięci. Desktop zapamiętuje wybrany folder w pliku Lumo/inbox.txt w lokalnym katalogu konfiguracji użytkownika. Można przekazywać zwykłe pliki jako argumenty polecenia lumo.

## Testy

```sh
bash tests/check.sh
```

Zestaw wymaga Linuksa, Cargo i JDK 21. Uruchamia testy Rusta i serwer testowy na 127.0.0.1, a następnie łączy się tym samym klientem Link.java, który trafia do APK. Sprawdza oba kierunki, błędny certyfikat i token, ponowne użycie tokenu, drugiego klienta, pusty plik, kolizje, nazwy Unicode, przerwanie i wznowienie w obu kierunkach, niezgodny fragment i inny identyfikator transferu oraz plik 256 MiB przy stercie JVM ograniczonej do 24 MiB. Test strumieniowy potrzebuje około 768 MiB miejsca.

Dodatkowy test ekranu ScreenPair.java można uruchomić przy otwartym oknie PC z opcją --loopback i jednym testowym plikiem w kolejce. Wymaga JDK, ZXing i zrzutu aktualnego okna z kodem QR. Odczytuje kod, porównuje zawartość pobranego pliku i odsyła kopię do folderu odbiorczego PC pod nazwą Odebrano.bin. W tym trybie prawdziwy telefon nie połączy się z komputerem.

```sh
mkdir -p target/qrtest
javac -encoding UTF-8 -cp android/build/zxing-core.jar -d target/qrtest android/src/dev/lumo/Link.java tests/ScreenPair.java
java -cp target/qrtest:android/build/zxing-core.jar dev.lumo.ScreenPair okno.png test.bin
```

## Stan wersji testowej

Sprawdzono okno na Linuksie pod X11 w maszynie wirtualnej, także po zmniejszeniu, odczyt QR ze zrzutu działającej aplikacji i transfery lokalne między Rustem i Javą. Skompilowano wersję Windows x64 i sprawdzono format PE oraz zależności. Zbudowano APK i zweryfikowano manifest i podpis. Nie uruchomiono tej wersji w natywnym Windows ani na urządzeniu z Androidem. Rzeczywisty aparat, systemowe udostępnianie, MediaStore, połączenie Wi-Fi i tethering USB wymagają sprawdzenia na urządzeniach.

Jeden telefon na sesję. Kolejka PC mieści 100 plików, każdy do 64 GiB. Foldery wymagają miejsca na lokalny ZIP. Limit archiwum wynosi 50 000 elementów oraz 64 poziomy podfolderów. Desktop odrzuca dowiązania i pliki specjalne. Android przegląda wyłącznie drzewo wskazane przez systemowy selektor. Transfery telefonu są przeznaczone do pracy z otwartą aplikacją. Kod QR jest poświadczeniem, więc korzystaj z własnego komputera i zaufanej sieci. Program nie przesyła plików przez serwer w internecie. Dokument wybrany z dostawcy chmurowego może wymagać wcześniejszego pobrania przez tego dostawcę.

Licencje i informacje o zależnościach są w third-party oraz android/assets. Skrypt third-party/notices.py odświeża zestawienie dla desktopu.
