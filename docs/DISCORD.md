# Setting up Discord

*[Türkçe aşağıda](#discord-kurulumu)*

Discord lets another program control your voice settings only through an application you own.
Creating one is free and takes a few minutes, once.

1. In the hub, open *Settings → Discord* and turn on *Show Discord in the hub*.
2. Open [discord.com/developers/applications](https://discord.com/developers/applications), choose
   *New Application* and give it any name.
3. Open its *OAuth2* page, switch on *Public Client*, add `http://127.0.0.1` under *Redirects* and save.
4. Copy the *Application ID* from *General Information* into the hub. The secret is not needed;
   never give it to anyone.
5. With Discord running, press *Connect* in the hub and confirm in the Discord window.

The buttons work while Discord is running. In a game, `Ctrl+Alt+Space` opens the hub.
*Share your screen* lets Discord ask what to share. Screen sharing and the soundboard are not part
of what Discord documents officially, so they may be missing.

---

# Discord kurulumu

Discord, ses ayarlarını başka bir programın yönetmesine yalnızca sana ait bir uygulama üzerinden
izin verir. Oluşturmak ücretsizdir ve bir kez, birkaç dakika sürer.

1. Hub'da *Ayarlar → Discord* sayfasını aç, *Discord'u hub'da göster* seçeneğini etkinleştir.
2. [discord.com/developers/applications](https://discord.com/developers/applications) adresinde
   *New Application* de ve istediğin adı ver.
3. *OAuth2* sayfasında *Public Client* seçeneğini aç, *Redirects* altına `http://127.0.0.1` ekle ve kaydet.
4. *General Information* sayfasındaki *Application ID*'yi hub'a yapıştır. Secret gerekmez; kimseyle paylaşma.
5. Discord açıkken hub'da *Bağlan*'a bas ve Discord penceresinde onayla.

Düğmeler Discord açıkken çalışır. Oyundayken hub'ı `Ctrl+Alt+Boşluk` açar. *Ekranını paylaş*
düğmesinde neyin paylaşılacağını Discord sorar. Ekran paylaşma ve ses paneli Discord'un resmî
belgelerinde yer almadığı için görünmeyebilir.
