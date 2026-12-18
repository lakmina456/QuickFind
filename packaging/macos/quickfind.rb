# Homebrew cask template. scripts/package-macos.sh fills in the version and checksum
# and writes dist/quickfind.rb. Publishing it (to a tap or homebrew/homebrew-cask) is a
# public post, so it is not done automatically.
cask "quickfind" do
  version "__VERSION__"
  sha256 "__SHA256__"

  url "https://github.com/lakmina456/QuickFind/releases/download/v#{version}/QuickFind-#{version}-macos-universal.dmg"
  name "QuickFind"
  desc "Find any file as you type"
  homepage "https://github.com/lakmina456/QuickFind"

  depends_on macos: ">= :big_sur"

  app "QuickFind.app"

  zap trash: "~/Library/Application Support/QuickFind"
end
