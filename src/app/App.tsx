import { Card, Flex, Heading, Text, Theme } from "@radix-ui/themes";

export default function App() {
  return (
    <Theme accentColor="teal" grayColor="slate">
      <Flex asChild direction="column" gap="4" p="4">
        <main>
          <Heading as="h1" size="5">مسنجر</Heading>
          <Card>
            <Heading as="h2" size="3" mb="2">پیام‌رسان شبکه محلی</Heading>
            <Text as="p" size="2" color="gray">
              ارتباط شبکه هنوز راه‌اندازی نشده است.
            </Text>
          </Card>
        </main>
      </Flex>
    </Theme>
  );
}
