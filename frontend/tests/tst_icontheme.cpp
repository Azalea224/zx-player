#include "desktopstyle.h"

#include <QDir>
#include <QFile>
#include <QIcon>
#include <QImage>
#include <QRegularExpression>
#include <QSet>
#include <QTest>

using namespace Qt::StringLiterals;

class TestIconTheme : public QObject
{
    Q_OBJECT

private:
    /// Every `icon.name` the window's QML uses.
    static QSet<QString> usedIcons()
    {
        QSet<QString> names;
        const QRegularExpression name(u"\"([a-z0-9-]+-symbolic)\""_s);
        for (const QString &sub : { u"qml"_s, u"style"_s }) {
            const QDir dir(QStringLiteral(ZX_SOURCE_DIR) + u'/' + sub);
            for (const QString &entry : dir.entryList({ u"*.qml"_s }, QDir::Files)) {
                QFile file(dir.filePath(entry));
                if (!file.open(QIODevice::ReadOnly))
                    continue;
                auto found = name.globalMatch(QString::fromUtf8(file.readAll()));
                while (found.hasNext())
                    names.insert(found.next().captured(1));
            }
        }
        return names;
    }

private slots:
    void everyIconTheWindowUsesIsInItsOwnTheme()
    {
        const QSet<QString> used = usedIcons();
        QVERIFY(used.contains(u"system-shutdown-symbolic"_s));
        for (const QString &icon : used) {
            const QString file =
                    u":/icons/%1/symbolic/%2.svg"_s.arg(desktopstyle::ownIconTheme(), icon);
            QVERIFY2(QFile::exists(file), qPrintable(file));
        }
    }

    void withNoThemeInstalledTheIconsStillDraw()
    {
        // No theme but the binary's own.
        QIcon::setThemeSearchPaths({ u":/icons"_s });
        QIcon::setThemeName(u"no-such-theme"_s);
        QIcon::setFallbackThemeName(desktopstyle::ownIconTheme());
        for (const QString &name : usedIcons()) {
            QVERIFY2(QIcon::hasThemeIcon(name), qPrintable(name));
            const QImage image = QIcon::fromTheme(name).pixmap(32, 32).toImage();
            QVERIFY2(!image.isNull(), qPrintable(name));
            int drawn = 0;
            for (int y = 0; y < image.height(); ++y) {
                for (int x = 0; x < image.width(); ++x)
                    drawn += qAlpha(image.pixel(x, y)) > 128;
            }
            // A line drawing: some of it drawn, most of it not.
            QVERIFY2(drawn > 20 && drawn < image.width() * image.height() / 2,
                     qPrintable(u"%1: %2 pixels"_s.arg(name).arg(drawn)));
        }
    }
};

QTEST_MAIN(TestIconTheme)
#include "tst_icontheme.moc"
